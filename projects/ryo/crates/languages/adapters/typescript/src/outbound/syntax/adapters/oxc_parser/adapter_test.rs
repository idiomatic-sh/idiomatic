//! The `oxc_parser` adapter of the syntax port: runs the port contract and pinned standard checks.
use super::types::OxcBuffers;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::extras::types::Extra;
use crate::domain::fields::types::Field;
use crate::domain::file_view::types::ParserScratch;
use crate::domain::nodes::types::Node;
use crate::domain::syntax::constants::COOKED_VALUE;
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::Kind;
use crate::domain::syntax::types::{Dialect, PatternNode};
use crate::domain::tokens::types::Token;
use crate::fixtures::contract::QuietKit;
use crate::outbound::syntax::fixtures::contract;
use crate::outbound::syntax::interface::SyntaxOutboundPort;
use ryo_language::Count;
use ryo_language::author::types::{ByteSlice, ValidatedSource};
use ryo_language::{
    FieldCode, Position, PropertyText, TokenState, TokenText, TreeEventsServicePort as _,
    TreeReportsServicePort as _,
};

use ryo_language::FileSummary;
use ryo_language::Instruments;
use ryo_language::MeasurementCount;
use ryo_language::OutcomeName;
use ryo_language::PointName;
use ryo_language::TokenDemand;
use ryo_language::TreeReadServicePort as TreeRead;
use ryo_language::TreesServicePort as FileTrees;

use ryo_language::walk::concepts::syntax_read::interface::SyntaxReadServicePort;
use ryo_replay::PointProbe;
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};
use strum::EnumCount as _;

/// Adapter test question.
#[derive(Clone, Copy, Debug)]
enum Input {
    /// Empty file produces only the `program` root node.
    EmptyRoot,
    /// Pinned `typescript-estree` reference dump under `tests/fixtures/standard/output.txt` matches root projection.
    PinnedStandard,
    /// Negative control: comparing a mismatched root reports a difference.
    WrongTreeIsADifference,
    /// Only the semantic facts report early errors.
    SemanticErrorSeparateFromSyntax,
    /// Flow and bindings use the same numbered node positions.
    LiveSemanticPositions,
}

/// Adapter test input.
const STANDARD: &str = "tests/fixtures/standard";
/// Empty string on pass, or diagnostic message on mismatch.
type Value = String;
/// Failure type (infallible for these cases).
type Failure = ();

/// Adapter-specific syntax cases, including pinned standard verification and negative control.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("an_empty_file_is_its_program_root"),
        word: Word::Succeeds,
        input: || Input::EmptyRoot,
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("pinned_standard_trees_match_typescript_estree"),
        word: Word::Succeeds,
        input: || Input::PinnedStandard,
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("wrong_tree_is_a_difference"),
        word: Word::Succeeds,
        input: || Input::WrongTreeIsADifference,
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("semantic_error_separate_from_syntax"),
        word: Word::Succeeds,
        input: || Input::SemanticErrorSeparateFromSyntax,
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("live_semantic_positions"),
        word: Word::Succeeds,
        input: || Input::LiveSemanticPositions,
        expect: Expect::Value(String::new()),
    },
];

/// Compares `actual_root` kind name against the root node line of a pinned `typescript-estree` dump.
fn diff_root(actual_root: &str, dump: &str) -> Option<String> {
    let expected_root = dump
        .lines()
        .find_map(|line| {
            let mut parts = line.split_whitespace();
            if parts.next() == Some("tree")
                && parts.next() == Some("0")
                && parts.next() == Some("N")
            {
                parts.next()
            } else {
                None
            }
        })
        .unwrap_or_default();
    if actual_root == expected_root {
        None
    } else {
        Some(format!("expected {expected_root}, got {actual_root}"))
    }
}

/// Evaluates one `Input` case against `SyntaxOxcParserAdapter`.
fn subject(ask: Input) -> Value {
    let adapter = super::factory::new(
        QuietKit,
        ryo_language::author::concepts::decoded::factory::new(QuietKit),
        crate::fixtures::contracts::numbered_fields(QuietKit),
        crate::lib_test::wiring::source(QuietKit),
        ryo_provider_fixtures::trees(QuietKit).lookup().clone(),
    );
    let standard = Path::new(env!("CARGO_MANIFEST_DIR")).join(STANDARD);
    match ask {
        Input::EmptyRoot => {
            let elements = contract::elements_of(&adapter, "");
            let first = elements
                .first()
                .map(|(kind, _)| <&str>::from(syntax_types::kind_name(*kind)));
            if first != Some("program") || elements.len() != 1_usize {
                return format!("unexpected empty elements: {elements:?}");
            }
            String::new()
        }
        Input::PinnedStandard => {
            let dump_path = standard.join("output.txt");
            let dump = match std::fs::read_to_string(&dump_path) {
                Ok(text) => text,
                Err(error) => return format!("missing {}: {error}", dump_path.display()),
            };
            let source_path = Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("tests/fixtures/relations/function/input.tsx");
            let source = match std::fs::read_to_string(&source_path) {
                Ok(text) => text,
                Err(error) => return format!("missing {}: {error}", source_path.display()),
            };
            let elements = contract::elements_of(&adapter, &source);
            let root = elements
                .first()
                .map_or("", |(kind, _)| <&str>::from(syntax_types::kind_name(*kind)));
            diff_root(root, &dump).unwrap_or_default()
        }
        Input::WrongTreeIsADifference => {
            if diff_root("identifier", "tree 0 N program 0 10\n").is_some() {
                String::new()
            } else {
                "negative control failed to report difference".to_owned()
            }
        }
        Input::SemanticErrorSeparateFromSyntax => {
            let mut tree = FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit));
            let kind_count =
                Count::from(Node::COUNT + Token::COUNT + Extra::COUNT + PatternNode::COUNT);
            let file_writer = TreeRead::writer(&mut tree, kind_count);
            let mut scratch = ParserScratch::default();
            let source = "let dup = 1;\nlet dup = 2;\n";
            let walked = contract::read(
                &adapter,
                &mut *file_writer,
                &mut scratch,
                &contract::request(source.as_bytes(), "sample.ts"),
            );
            if let Err(err) = walked {
                return format!("walk failed unexpectedly: {err:?}");
            }
            let finalized = TreeRead::finished(file_writer).as_ref();
            let parse_errors = usize::from(FileSummary::from(finalized).errors);
            if parse_errors != 0_usize {
                return format!("syntax-only read unexpectedly ran oxc_semantic ({parse_errors})");
            }
            if scratch.walk.semantics.diagnostics.is_empty() {
                "missing duplicate-let early error".to_owned()
            } else {
                String::new()
            }
        }
        Input::LiveSemanticPositions => check_live_positions(),
    }
}

/// Completed production passes, in completion order.
#[derive(Clone, Debug, Default)]
struct OxcPassLog(Arc<Mutex<Vec<PointName>>>);

impl Instruments for OxcPassLog {
    type Start = PointName;
    fn enter(&self, point: PointName) -> PointName {
        point
    }
    fn leave(&self, start: PointName, _counts: &[MeasurementCount]) {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(start);
    }
    fn outcome(&self, _point: PointName, _outcome: OutcomeName) {}
}

impl OxcPassLog {
    fn completed(&self) -> Vec<PointName> {
        std::mem::take(&mut *self.0.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

/// Check semantic positions across TS, TSX and JavaScript.
fn check_live_positions() -> String {
    let log = OxcPassLog::default();
    let adapter = recording_adapter(&log);
    let samples = [
        (
            "sample.ts",
            Dialect::TypeScript,
            "let dup = 1;\nlet dup = 2;\nexport function f(x: number) { const y = { x }; return y.x; }\nexport { dup };\n",
        ),
        (
            "sample.tsx",
            Dialect::Tsx,
            "class C { constructor(public readonly id: number = 1) {} }\nconst Comp = ({ label }: { label: string }) => { const label2 = label; return <div title={label2}>{label}</div>; };\n",
        ),
        (
            "sample.js",
            Dialect::JavaScript,
            "function g(flag) { let v = 1; { let v = 2; if (flag) return v; } while (true) { break; } return v; }\n",
        ),
    ];
    let kind_count = Count::from(Node::COUNT + Token::COUNT + Extra::COUNT + PatternNode::COUNT);
    for (path, dialect, source) in samples {
        let mut tree = FileTrees::empty(&ryo_provider_fixtures::trees(log.clone()));
        let file_writer = TreeRead::writer(&mut tree, kind_count);
        let mut scratch = ParserScratch::default();
        if let Err(err) = contract::read(
            &adapter,
            &mut *file_writer,
            &mut scratch,
            &contract::request(source.as_bytes(), path),
        ) {
            return format!("walk failed unexpectedly for {dialect:?}: {err:?}");
        }
        let read = file_writer.finished();
        let points = log.completed();
        for pass in [
            ".read",
            ".write_nodes",
            ".analyze",
            ".project_tokens",
            ".semantic_facts",
            ".project_graph",
            ".classify",
        ] {
            assert_eq!(
                points
                    .iter()
                    .filter(|point| <&str>::from(**point).ends_with(pass))
                    .count(),
                1
            );
        }
        let flow = &scratch.walk.flow;
        assert!(!flow.blocks.is_empty() && !flow.members.is_empty() && !flow.steps.is_empty());
        assert_ne!(scratch.walk.semantics.references.len(), 0);
        for reference in &scratch.walk.semantics.references {
            assert!(
                flow.members
                    .iter()
                    .any(|member| member.node == reference.at)
            );
            assert!(matches!(
                syntax_types::kind_of(read.kind_of(reference.at)),
                Kind::Node(Node::Identifier | Node::JSXIdentifier)
            ));
        }
    }
    String::new()
}

#[test]
fn succeeds() {
    let adapter = super::factory::new(
        QuietKit,
        ryo_language::author::concepts::decoded::factory::new(QuietKit),
        crate::fixtures::contracts::numbered_fields(QuietKit),
        crate::lib_test::wiring::source(QuietKit),
        ryo_provider_fixtures::trees(QuietKit).lookup().clone(),
    );
    contract::check(&adapter);
    let log = OxcPassLog::default();
    let formatter =
        "ryo_language::author::concepts::decoded::service::Binary64Writer.binary64_text";
    let point = PointProbe::new(formatter);
    let measured = super::factory::new(
        QuietKit,
        ryo_language::author::concepts::decoded::factory::new(point.worker().at_point(formatter)),
        crate::fixtures::contracts::numbered_fields(QuietKit),
        crate::lib_test::wiring::source(log.clone()),
        ryo_provider_fixtures::trees(QuietKit).lookup().clone(),
    );
    let sample = "const café = 1;";
    assert_eq!(
        point
            .verify_once(|| contract::elements_of(&measured, sample))
            .expect("the selected decoder formats the one numeric literal"),
        contract::elements_of(&adapter, sample)
    );
    assert_eq!(log.completed(), Vec::<PointName>::new());
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}

/// Bind the source reader and parser passes to the same recorder.
fn recording_adapter(
    log: &OxcPassLog,
) -> impl SyntaxReadServicePort<OxcPassLog, Scratch = ParserScratch<OxcBuffers>>
+ SyntaxOutboundPort<Projection = OxcBuffers> {
    let reader = crate::lib_test::wiring::source(log.clone());
    super::factory::new(
        log.clone(),
        ryo_language::author::concepts::decoded::factory::new(log.clone()),
        crate::fixtures::contracts::numbered_fields(log.clone()),
        reader,
        ryo_provider_fixtures::trees(QuietKit).lookup().clone(),
    )
}

#[test]
fn nodes_only_omits_leaf_collection_and_keeps_node_ids() {
    let log = OxcPassLog::default();
    let adapter = recording_adapter(&log);
    let mut tree = FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit));
    let mut scratch = ParserScratch::default();
    let source = b"const answer = 'value'; // comment";
    let mut prefix = Vec::new();
    for demand in [TokenDemand::NodesOnly, TokenDemand::WithTokens] {
        let writer = tree.projected_writer(
            Count::from(Node::COUNT + Token::COUNT + Extra::COUNT + PatternNode::COUNT),
            demand,
            source.len().into(),
        );
        contract::read(
            &adapter,
            writer,
            &mut scratch,
            &contract::request(source, "sample.ts"),
        )
        .expect("parse valid TypeScript");
        let read = writer.finished();
        let kinds = read.kind_codes();
        if demand == TokenDemand::NodesOnly {
            assert_eq!(read.node_count(), read.element_count());
            assert!(
                !log.completed()
                    .iter()
                    .any(|point| <&str>::from(*point).ends_with(".project_tokens"))
            );
            prefix.extend_from_slice(kinds);
        } else {
            assert!(kinds.len() > prefix.len());
            assert_eq!(usize::from(read.node_count()), prefix.len());
            assert!(kinds.starts_with(&prefix));
        }
    }
}

#[test]
fn mixed_children_have_exact_positions_and_fields() {
    let adapter = recording_adapter(&OxcPassLog::default());
    let mut tree = FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit));
    let mut scratch = adapter.scratch();
    let source = b"a + b;";
    let kinds = Count::from(Node::COUNT + Token::COUNT + Extra::COUNT + PatternNode::COUNT);
    let writer = tree.projected_writer(kinds, TokenDemand::WithTokens, source.len().into());
    contract::read(
        &adapter,
        writer,
        &mut scratch,
        &contract::request(source, "a.ts"),
    )
    .expect("expression");
    assert_eq!(writer.token_state(), TokenState::Materialized);
    let read = writer.finished();
    assert_eq!(usize::from(read.node_count()), 5);
    assert_eq!(usize::from(read.element_count()), 11);
    assert_eq!(
        read.children_of(2.into()),
        &[3.into(), 6.into(), 7.into(), 8.into(), 4.into()]
    );
    assert_eq!(read.field_of(3.into()), FieldCode::from(Field::Left));
    assert_eq!(read.field_of(4.into()), FieldCode::from(Field::Right));
    for (index, (kind, parent, ordinal, field)) in [
        (Kind::Token(Token::Identifier), 3, 0, Field::None),
        (Kind::Extra(Extra::Whitespace), 2, 1, Field::None),
        (Kind::Token(Token::Punctuator), 2, 2, Field::Operator),
        (Kind::Extra(Extra::Whitespace), 2, 3, Field::None),
        (Kind::Token(Token::Identifier), 4, 0, Field::None),
        (Kind::Token(Token::Punctuator), 1, 1, Field::None),
    ]
    .into_iter()
    .enumerate()
    {
        let start = u32::try_from(index).expect("small fixture");
        let at = Position::from(5 + start);
        assert_eq!(syntax_types::kind_of(read.kind_of(at)), kind);
        assert_eq!(read.parent_of(at), parent.into());
        assert_eq!(read.ordinal_of(at), ordinal.into());
        assert_eq!(read.field_of(at), FieldCode::from(field));
        assert_eq!(
            read.span_of(at),
            crate::fixtures::contracts::span(start, start + 1)
        );
        assert_eq!(read.decoded_of(at), TokenText::AsWritten);
    }
}

#[test]
fn interrupted_write_and_malformed_suffix_do_not_leak_into_the_next_file() {
    let adapter = recording_adapter(&OxcPassLog::default());
    let mut tree = FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit));
    let mut scratch = adapter.scratch();
    let kinds = Count::from(Node::COUNT + Token::COUNT + Extra::COUNT + PatternNode::COUNT);
    let stale = tree.projected_writer(kinds, TokenDemand::WithTokens, 20.into());
    stale.defer_tokens();
    stale.enter_node(0.into(), 0.into(), 0.into());
    let prefix = "\u{feff}const café = '\\x61';";
    let mut bytes = prefix.as_bytes().to_vec();
    bytes.extend_from_slice(b"\xf0\x9fBAD\xff");
    let checked = ValidatedSource::from(ByteSlice::from(bytes.as_slice()));
    let mut request = contract::request(&bytes, "a.ts");
    request.source = (&checked).into();
    for demand in [TokenDemand::WithTokens, TokenDemand::NodesOnly] {
        let writer = tree.projected_writer(kinds, demand, bytes.len().into());
        contract::read(&adapter, writer, &mut scratch, &request).expect("recover prefix");
        let read = writer.finished();
        let mut errors = read.diagnostics();
        assert_eq!(errors.len(), 1);
        let error = errors.next().expect("UTF-8 diagnostic");
        assert_eq!(<&str>::from(error.message), super::constants::NOT_UTF8);
        assert_eq!(usize::try_from(u32::from(error.start)), Ok(prefix.len()));
        assert_eq!(usize::try_from(u32::from(error.end)), Ok(bytes.len()));
        assert_eq!(read.span_of(0.into()).end, error.end);
        if demand == TokenDemand::NodesOnly {
            assert_eq!(read.element_count(), read.node_count());
            assert_eq!(read.token_state(), TokenState::Deferred);
            assert_eq!(scratch.walk.flow.members.len(), 0);
        } else {
            let last = Position::from(
                u32::try_from(usize::from(read.element_count()) - 1).expect("suffix position"),
            );
            assert_eq!(
                syntax_types::kind_of(read.kind_of(last)),
                Kind::Extra(Extra::Error)
            );
            assert_eq!(read.span_of(last).start, error.start);
            assert_eq!(read.span_of(last).end, error.end);
            assert_eq!(
                read.property_of(4.into(), COOKED_VALUE),
                PropertyText::Recorded("a".into())
            );
        }
    }
    let writer = tree.projected_writer(kinds, TokenDemand::WithTokens, 0.into());
    contract::read(
        &adapter,
        writer,
        &mut scratch,
        &contract::request(b"", "b.ts"),
    )
    .expect("empty program");
    let read = writer.finished();
    assert_eq!(read.token_state(), TokenState::Materialized);
    assert_eq!(usize::from(read.element_count()), 1);
    assert_eq!(read.diagnostics().len(), 0);
    assert_eq!(scratch.walk.semantics.references.len(), 0);
}
