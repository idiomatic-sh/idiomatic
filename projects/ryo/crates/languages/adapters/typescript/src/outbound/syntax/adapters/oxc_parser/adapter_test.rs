//! The `oxc_parser` adapter of the syntax port: runs the port contract and pinned standard checks.
use super::constants::ALLOCATOR_RETAIN_BYTES;
use super::types::OxcBuffers;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::extras::types::Extra;
use crate::domain::fields::types::Field;
use crate::domain::file_view::types::{ParserScratch, WalkBuffers};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::constants::COOKED_VALUE;
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::Kind;
use crate::domain::syntax::types::{Dialect, PatternNode};
use crate::domain::tokens::types::Token;
use crate::fixtures::contract::{QuietKit, SampleText};
use crate::fixtures::contracts;
use crate::fixtures::reading::Cell;
use crate::outbound::syntax::fixtures::contract as syntax_contract;
use crate::outbound::syntax::interface::SyntaxOutboundPort;
use oxc_allocator::Allocator;
use ryo_language::Count;
use ryo_language::ExpressionShape;
use ryo_language::SyntaxAcceptance;
use ryo_language::SyntaxProperty;
use ryo_language::author::types::{ByteSlice, ValidatedSource};
use ryo_language::connection::concepts::fillers::interface::FillersServicePort as _;
use ryo_language::connection::errors::WalkError;
use ryo_language::connection::types::{FieldRequest, FillDemand, WalkRequest};
use ryo_language::walk::concepts::syntax_session::interface::SyntaxSessionServicePort as _;
use ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue;
use ryo_language::walk::concepts::syntax_stream::schema::{CommentDemand, FactRequest, FileFacts};
use ryo_language::walk::concepts::syntax_visit::schema::SyntaxDemand;
use ryo_language::walk::concepts::syntax_visit::{
    interface::SyntaxVisitServicePort,
    schema::{ChildKinds, SyntaxNode, VisitDecision},
};
use ryo_language::{
    FieldCode, Position, PropertyText, TokenState, TokenText, TreeEventsServicePort as _,
    TreeReportsServicePort as _,
};
use ryo_language::{GrammarClosure, KindBits};

use ryo_language::FileSummary;
use ryo_language::Instruments;
use ryo_language::MeasurementCount;
use ryo_language::OutcomeName;
use ryo_language::PointName;
use ryo_language::TokenDemand;
use ryo_language::TreeReadServicePort as TreeRead;
use ryo_language::TreesServicePort as FileTrees;

use ryo_language::walk::concepts::syntax_read::interface::{
    ReadServicePort as _, SyntaxReadServicePort,
};
use ryo_replay::PointProbe;
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};
use strum::EnumCount as _;

/// Adapter test question.
#[derive(Clone, Copy, Debug)]
enum Input {
    /// Verify the projected tree and its recorded passes.
    Projection(fn()),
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
        name: CaseName("arena_retains_normal_chunks_and_drops_oversized_chunks"),
        word: Word::Succeeds,
        input: || Input::Projection(arena_retains_normal_chunks_and_drops_oversized_chunks),
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("expression_facts_use_the_file_dialect"),
        word: Word::Succeeds,
        input: || Input::Projection(expression_facts_use_the_file_dialect),
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("numeric_exact_distinguishes_rounding_from_spelling"),
        word: Word::Succeeds,
        input: || Input::Projection(numeric_exact_distinguishes_rounding_from_spelling),
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("skipping_a_type_preserves_the_next_sibling_and_lexeme"),
        word: Word::Succeeds,
        input: || Input::Projection(skipping_a_type_preserves_the_next_sibling_and_lexeme),
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("native_stream_preserves_the_grammar"),
        word: Word::Succeeds,
        input: || Input::Projection(native_stream_preserves_the_grammar),
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("nodes_only_omits_leaf_collection_and_keeps_node_records"),
        word: Word::Succeeds,
        input: || Input::Projection(nodes_only_omits_leaf_collection_and_keeps_node_records),
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("unwanted_fields_skip_classification_in_both_modes"),
        word: Word::Succeeds,
        input: || Input::Projection(unwanted_fields_skip_classification_in_both_modes),
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("shorthand_default_has_canonical_nodes_tokens_and_flow"),
        word: Word::Succeeds,
        input: || Input::Projection(shorthand_default_has_canonical_nodes_tokens_and_flow),
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("mixed_children_have_exact_positions_and_fields"),
        word: Word::Succeeds,
        input: || Input::Projection(mixed_children_have_exact_positions_and_fields),
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("interrupted_write_and_malformed_suffix_do_not_leak_into_the_next_file"),
        word: Word::Succeeds,
        input: || {
            Input::Projection(interrupted_write_and_malformed_suffix_do_not_leak_into_the_next_file)
        },
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("parameter_decorators_keep_literal_and_identifier_owners"),
        word: Word::Succeeds,
        input: || Input::Projection(parameter_decorators_keep_literal_and_identifier_owners),
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("equivalent_decorators_share_expression_shapes"),
        word: Word::Succeeds,
        input: || Input::Projection(equivalent_decorators_share_expression_shapes),
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("jsx_attribute_names_preserve_boolean_and_null_tokens"),
        word: Word::Succeeds,
        input: || Input::Projection(jsx_attribute_names_preserve_boolean_and_null_tokens),
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("incomplete_template_cannot_own_invalid_utf8_suffix"),
        word: Word::Succeeds,
        input: || Input::Projection(incomplete_template_cannot_own_invalid_utf8_suffix),
        expect: Expect::Value(String::new()),
    },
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
        contracts::parser_fields(QuietKit),
        crate::lib_test::wiring::source(QuietKit),
        ryo_provider_fixtures::trees(QuietKit).lookup().clone(),
    );
    let standard = Path::new(env!("CARGO_MANIFEST_DIR")).join(STANDARD);
    match ask {
        Input::Projection(check) => {
            check();
            String::new()
        }
        Input::EmptyRoot => {
            let elements = syntax_contract::elements_of(&adapter, "");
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
            let elements = syntax_contract::elements_of(&adapter, &source);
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
            let walked = read_analyzed(
                &adapter,
                &mut *file_writer,
                &mut scratch,
                Dialect::TypeScript,
                &syntax_contract::request(source.as_bytes(), "sample.ts"),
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

/// Ask for the live analysis exactly as a semantic or flow fill does.
fn read_analyzed<S>(
    adapter: &S,
    writer: &mut impl TreeRead,
    scratch: &mut ParserScratch<S::Projection>,
    dialect: Dialect,
    request: &WalkRequest<'_>,
) -> Result<(), WalkError>
where
    S: SyntaxOutboundPort,
{
    S::Script::from((adapter, writer, scratch, dialect)).read(&WalkRequest {
        fills: FillDemand::Wanted,
        ..*request
    })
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
        if let Err(err) = read_analyzed(
            &adapter,
            &mut *file_writer,
            &mut scratch,
            dialect,
            &syntax_contract::request(source.as_bytes(), path),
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
        contracts::parser_fields(QuietKit),
        crate::lib_test::wiring::source(QuietKit),
        ryo_provider_fixtures::trees(QuietKit).lookup().clone(),
    );
    crate::outbound::syntax::fixtures::contract::check(&adapter);
    let log = OxcPassLog::default();
    let formatter =
        "ryo_language::author::concepts::decoded::service::Binary64Writer.binary64_text";
    let point = PointProbe::new(formatter);
    let measured = super::factory::new(
        QuietKit,
        ryo_language::author::concepts::decoded::factory::new(point.worker().at_point(formatter)),
        contracts::parser_fields(QuietKit),
        crate::lib_test::wiring::source(log.clone()),
        ryo_provider_fixtures::trees(QuietKit).lookup().clone(),
    );
    let sample = "const café = 1;";
    assert_eq!(
        point
            .verify_once(|| syntax_contract::elements_of(&measured, sample))
            .expect("the selected decoder formats the one numeric literal"),
        syntax_contract::elements_of(&adapter, sample)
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
        contracts::parser_fields(log.clone()),
        reader,
        ryo_provider_fixtures::trees(QuietKit).lookup().clone(),
    )
}

fn nodes_only_omits_leaf_collection_and_keeps_node_records() {
    let log = OxcPassLog::default();
    let adapter = recording_adapter(&log);
    let mut tree = FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit));
    let mut scratch = adapter.scratch();
    let kinds = Count::from(Node::COUNT + Token::COUNT + Extra::COUNT + PatternNode::COUNT);
    for source in [
        "const answer = 'value'; // comment",
        "function f(x: number) { return x; }",
        "const g = (x: number) => x;",
        "class C extends B {}",
        "const { x = 1 } = obj; const h = ({ a = 2 }) => (a);",
        "class C { a(@dec('x') p: string) {} }",
        "for (; x; y++) {} for (;;z()) break; switch (x) { case 1: f(); break; default: g(); }",
        "export { x } from 'a'; export * as y from 'b'; type X = import('a').Y;",
        "interface I { f<T extends X = Y>(p: T): T; } type M<T> = { [K in keyof T as K]: T[K] };",
    ] {
        let mut nodes = Vec::new();
        for demand in [TokenDemand::NodesOnly, TokenDemand::WithTokens] {
            let writer = tree.projected_writer(kinds, demand, source.len().into());
            syntax_contract::read(
                &adapter,
                writer,
                &mut scratch,
                &syntax_contract::request(source.as_bytes(), "sample.ts"),
            )
            .expect("parse valid TypeScript");
            let read = writer.finished();
            let points = log.completed();
            assert!(
                !points
                    .iter()
                    .any(|point| <&str>::from(*point).ends_with(".analyze"))
            );
            assert_eq!(
                points
                    .iter()
                    .any(|point| <&str>::from(*point).ends_with(".project_tokens")),
                demand == TokenDemand::WithTokens
            );
            let records = (0..usize::from(read.node_count()))
                .map(|index| {
                    let at = Position::from(u32::try_from(index).expect("small fixture"));
                    (
                        syntax_types::kind_of(read.kind_of(at)),
                        read.span_of(at),
                        read.parent_of(at),
                        read.field_of(at),
                    )
                })
                .collect::<Vec<_>>();
            if demand == TokenDemand::NodesOnly {
                assert_eq!(read.node_count(), read.element_count());
                nodes = records;
            } else {
                assert!(usize::from(read.element_count()) > nodes.len());
                assert_eq!(nodes, records, "{source}");
            }
        }
        let expected = match source {
            "function f(x: number) { return x; }" => &[(11, Field::Params)][..],
            "const g = (x: number) => x;" => &[(11, Field::Params), (25, Field::Body)][..],
            "class C extends B {}" => &[(16, Field::SuperClass)][..],
            _ => &[],
        };
        for &(start, role) in expected {
            assert!(
                nodes.iter().any(
                    |&(kind, span, _, field)| kind == Kind::Node(Node::Identifier)
                        && u32::from(span.start) == start
                        && field == FieldCode::from(role)
                ),
                "{source}: {nodes:?}"
            );
        }
    }
}

fn unwanted_fields_skip_classification_in_both_modes() {
    let log = OxcPassLog::default();
    let adapter = recording_adapter(&log);
    let mut tree = FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit));
    let mut scratch = adapter.scratch();
    let kinds = Count::from(Node::COUNT + Token::COUNT + Extra::COUNT + PatternNode::COUNT);
    let source = b"function f(x: number) { return x + 1; }";
    let mut request = syntax_contract::request(source, "sample.ts");
    request.fields = FieldRequest::Unwanted;
    for demand in [TokenDemand::WithTokens, TokenDemand::NodesOnly] {
        let writer = tree.projected_writer(kinds, demand, source.len().into());
        syntax_contract::read(&adapter, writer, &mut scratch, &request).expect("function");
        let read = writer.finished();
        assert_eq!(read.field_of(1.into()), FieldCode::from(Field::None));
        assert!(
            !log.completed()
                .iter()
                .any(|point| <&str>::from(*point).ends_with(".classify"))
        );
    }
}

fn shorthand_default_has_canonical_nodes_tokens_and_flow() {
    let adapter = recording_adapter(&OxcPassLog::default());
    let mut tree = FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit));
    let mut scratch = adapter.scratch();
    let kinds = Count::from(Node::COUNT + Token::COUNT + Extra::COUNT + PatternNode::COUNT);
    let source = b"const { x = 1 } = obj;";
    let writer = tree.projected_writer(kinds, TokenDemand::WithTokens, source.len().into());
    read_analyzed(
        &adapter,
        writer,
        &mut scratch,
        Dialect::TypeScript,
        &syntax_contract::request(source, "sample.ts"),
    )
    .expect("binding");
    let read = writer.finished();
    let nodes = [
        (Node::Program, 0, 22, 0, 0, Field::None),
        (Node::VariableDeclaration, 0, 22, 0, 0, Field::Body),
        (Node::VariableDeclarator, 6, 21, 1, 2, Field::Declarations),
        (Node::ObjectPattern, 6, 15, 2, 0, Field::Id),
        (Node::Property, 8, 13, 3, 2, Field::Properties),
        (Node::AssignmentPattern, 8, 13, 4, 0, Field::Value),
        (Node::Identifier, 8, 9, 5, 0, Field::Left),
        (Node::Literal, 12, 13, 5, 4, Field::Right),
        (Node::Identifier, 8, 9, 4, 1, Field::Key),
        (Node::Identifier, 18, 21, 2, 4, Field::Init),
    ];
    assert_eq!(usize::from(read.node_count()), nodes.len());
    for (index, (kind, start, end, parent, ordinal, field)) in nodes.into_iter().enumerate() {
        let at = Position::from(u32::try_from(index).expect("small fixture"));
        assert_eq!(
            syntax_types::kind_of(read.kind_of(at)),
            Kind::Node(kind),
            "{index}"
        );
        assert_eq!(read.span_of(at), contracts::span(start, end), "{index}");
        assert_eq!(read.parent_of(at), parent.into(), "{index}");
        assert_eq!(read.ordinal_of(at), ordinal.into(), "{index}");
        assert_eq!(read.field_of(at), FieldCode::from(field), "{index}");
    }
    let tokens = [
        (0, 5, 1, 0),
        (5, 6, 1, 1),
        (6, 7, 3, 0),
        (7, 8, 3, 1),
        (8, 9, 6, 0),
        (9, 10, 5, 1),
        (10, 11, 5, 2),
        (11, 12, 5, 3),
        (12, 13, 7, 0),
        (13, 14, 3, 3),
        (14, 15, 3, 4),
        (15, 16, 2, 1),
        (16, 17, 2, 2),
        (17, 18, 2, 3),
        (18, 21, 9, 0),
        (21, 22, 1, 3),
    ];
    assert_eq!(
        usize::from(read.element_count()),
        nodes.len() + tokens.len()
    );
    for (index, (start, end, parent, ordinal)) in tokens.into_iter().enumerate() {
        let at = Position::from(u32::try_from(nodes.len() + index).expect("small fixture"));
        assert_eq!(read.span_of(at), contracts::span(start, end), "{index}");
        assert_eq!(read.parent_of(at), parent.into(), "{index}");
        assert_eq!(read.ordinal_of(at), ordinal.into(), "{index}");
    }
    assert_shorthand_flow(&scratch.walk);
}

/// Oxc emits the key before the default, so semantic ID order differs from writer order.
fn assert_shorthand_flow(walk: &WalkBuffers) {
    let flow = &walk.flow;
    assert_eq!(
        flow.members
            .iter()
            .map(|member| (u32::from(member.node), u32::from(member.block)))
            .collect::<Vec<_>>(),
        [
            (0, 1),
            (1, 1),
            (2, 1),
            (3, 1),
            (4, 1),
            (8, 1),
            (5, 1),
            (6, 1),
            (7, 1),
            (9, 1)
        ]
    );
    assert_eq!(
        flow.steps
            .iter()
            .map(|step| (
                u32::from(step.node),
                u32::from(step.block),
                u32::from(step.ordinal)
            ))
            .collect::<Vec<_>>(),
        [(1, 1, 0)]
    );
    assert_eq!(
        walk.semantics
            .references
            .iter()
            .map(|reference| u32::from(reference.at))
            .collect::<Vec<_>>(),
        [9]
    );
}

fn mixed_children_have_exact_positions_and_fields() {
    let adapter = recording_adapter(&OxcPassLog::default());
    let mut tree = FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit));
    let mut scratch = adapter.scratch();
    let source = b"a + b;";
    let kinds = Count::from(Node::COUNT + Token::COUNT + Extra::COUNT + PatternNode::COUNT);
    let writer = tree.projected_writer(kinds, TokenDemand::WithTokens, source.len().into());
    syntax_contract::read(
        &adapter,
        writer,
        &mut scratch,
        &syntax_contract::request(source, "a.ts"),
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
        assert_eq!(read.span_of(at), contracts::span(start, start + 1));
        assert_eq!(read.decoded_of(at), TokenText::AsWritten);
    }
}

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
    let mut request = syntax_contract::request(&bytes, "a.ts");
    request.source = (&checked).into();
    for demand in [TokenDemand::WithTokens, TokenDemand::NodesOnly] {
        let writer = tree.projected_writer(kinds, demand, bytes.len().into());
        syntax_contract::read(&adapter, writer, &mut scratch, &request).expect("recover prefix");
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
    syntax_contract::read(
        &adapter,
        writer,
        &mut scratch,
        &syntax_contract::request(b"", "b.ts"),
    )
    .expect("empty program");
    let read = writer.finished();
    assert_eq!(read.token_state(), TokenState::Materialized);
    assert_eq!(usize::from(read.element_count()), 1);
    assert_eq!(read.diagnostics().len(), 0);
    assert_eq!(scratch.walk.semantics.references.len(), 0);
}

fn parameter_decorators_keep_literal_and_identifier_owners() {
    let adapter = recording_adapter(&OxcPassLog::default());
    let mut tree = FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit));
    let mut scratch = adapter.scratch();
    let kinds = Count::from(Node::COUNT + Token::COUNT + Extra::COUNT + PatternNode::COUNT);
    let source = r#"class C { a(@dec('x') p: string) {} b(@dec("x") p: string) {} c(@d\u0065c('x') p = 1) {} }"#;
    let writer = tree.projected_writer(kinds, TokenDemand::WithTokens, source.len().into());
    syntax_contract::read(
        &adapter,
        writer,
        &mut scratch,
        &syntax_contract::request(source.as_bytes(), "a.ts"),
    )
    .expect("decorators");
    let read = writer.finished();
    let mut seen = Vec::new();
    for index in usize::from(read.node_count())..usize::from(read.element_count()) {
        let at = Position::from(u32::try_from(index).expect("small fixture"));
        let span = read.span_of(at);
        let start = usize::try_from(u32::from(span.start)).expect("start");
        let end = usize::try_from(u32::from(span.end)).expect("end");
        let text = source.get(start..end).expect("token");
        let parent = read.parent_of(at);
        let kind = syntax_types::kind_of(read.kind_of(parent));
        match text {
            "@" => assert_eq!(kind, Kind::Node(Node::Decorator)),
            "dec" | r"d\u0065c" => {
                assert_eq!(kind, Kind::Node(Node::Identifier));
                if text != "dec" {
                    assert_eq!(
                        read.property_of(parent, COOKED_VALUE),
                        PropertyText::Recorded("dec".into())
                    );
                }
            }
            "'x'" | "\"x\"" => {
                assert_eq!(kind, Kind::Node(Node::Literal));
                assert_eq!(
                    read.property_of(parent, COOKED_VALUE),
                    PropertyText::Recorded("x".into())
                );
            }
            _ => continue,
        }
        seen.push(text);
    }
    assert_eq!(
        seen,
        [
            "@",
            "dec",
            "'x'",
            "@",
            "dec",
            "\"x\"",
            "@",
            r"d\u0065c",
            "'x'"
        ]
    );
}

fn equivalent_decorators_share_expression_shapes() {
    let source = r#"class C { a(@dec('x') p: string) {} b(@dec("x") p: string) {} c(@d\u0065c('x') p: string) {} d(@dec('y') p: string) {} }"#;
    let reading = contracts::probe(QuietKit, QuietKit)
        .reading::<ExpressionShape>("sample.ts".into(), SampleText(source))
        .expect("shape rows");
    let shape = |text: &str| {
        let start = u32::try_from(source.find(text).expect("decorator")).expect("offset") + 1;
        let end = start + u32::try_from(text.len()).expect("length");
        reading
            .rows
            .iter()
            .find_map(|row| match row.as_slice() {
                [_, Cell::Node(class), _, Cell::Span(from, to)]
                    if from.column == start && to.column == end =>
                {
                    Some(*class)
                }
                _ => None,
            })
            .expect("decorator class")
    };
    let first = shape("@dec('x')");
    assert_eq!(first, shape("@dec(\"x\")"));
    assert_eq!(first, shape(r"@d\u0065c('x')"));
    assert_ne!(first, shape("@dec('y')"));
}

fn jsx_attribute_names_preserve_boolean_and_null_tokens() {
    let adapter = recording_adapter(&OxcPassLog::default());
    let mut tree = FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit));
    let mut scratch = adapter.scratch();
    let kinds = Count::from(Node::COUNT + Token::COUNT + Extra::COUNT + PatternNode::COUNT);
    let source = b"const el = <div true false null class />;";
    let writer = tree.projected_writer(kinds, TokenDemand::WithTokens, source.len().into());
    syntax_contract::read(
        &adapter,
        writer,
        &mut scratch,
        &syntax_contract::request(source, "a.tsx"),
    )
    .expect("JSX");
    let read = writer.finished();
    let names = (usize::from(read.node_count())..usize::from(read.element_count()))
        .map(|index| Position::from(u32::try_from(index).expect("small fixture")))
        .filter(|&at| {
            syntax_types::kind_of(read.kind_of(read.parent_of(at)))
                == Kind::Node(Node::JSXIdentifier)
        })
        .map(|at| syntax_types::kind_of(read.kind_of(at)))
        .collect::<Vec<_>>();
    assert_eq!(
        names,
        [
            Token::JsxIdentifier,
            Token::Boolean,
            Token::Boolean,
            Token::Null,
            Token::JsxIdentifier
        ]
        .map(Kind::Token)
    );
}

fn incomplete_template_cannot_own_invalid_utf8_suffix() {
    let adapter = recording_adapter(&OxcPassLog::default());
    let mut tree = FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit));
    let mut scratch = adapter.scratch();
    let kinds = Count::from(Node::COUNT + Token::COUNT + Extra::COUNT + PatternNode::COUNT);
    let source = b"`hello\xff";
    let writer = tree.projected_writer(kinds, TokenDemand::WithTokens, source.len().into());
    syntax_contract::read(
        &adapter,
        writer,
        &mut scratch,
        &syntax_contract::request(source, "a.ts"),
    )
    .expect("malformed template");
    let read = writer.finished();
    let last =
        Position::from(u32::try_from(usize::from(read.element_count()) - 1).expect("suffix"));
    assert_eq!(
        syntax_types::kind_of(read.kind_of(last)),
        Kind::Extra(Extra::Error)
    );
    assert_eq!(read.span_of(last), contracts::span(6, 7));
    assert_eq!(read.parent_of(last), 0.into());
    assert_eq!(read.span_of(0.into()), contracts::span(0, 7));
}

#[derive(Default)]
struct Events {
    grammar: Vec<GrammarClosure>,
    skip: Option<KindBits>,
    nodes: Vec<(SyntaxNode, u32)>,
    masks: Vec<ChildKinds>,
    next: Option<ChildKinds>,
    stack: Vec<usize>,
    requests: usize,
}

impl SyntaxVisitServicePort for Events {
    fn wants_fields(&self, _: KindBits) -> SyntaxDemand {
        SyntaxDemand::Resolve
    }
    fn wants_children(&self, _: KindBits) -> SyntaxDemand {
        SyntaxDemand::Resolve
    }
    fn wants_tag(&self, _: KindBits) -> SyntaxDemand {
        SyntaxDemand::Resolve
    }
    fn token_demand(&self, _: KindBits, _: u32, _: u32) -> TokenDemand {
        TokenDemand::WithTokens
    }
    fn token_kinds(&self) -> ChildKinds {
        ChildKinds(u64::MAX)
    }
    fn visit_leaf(&mut self, node: SyntaxNode, end: u32) {
        if self.begin_node(
            u16::try_from(node.kind).expect("valid kind").into(),
            ChildKinds(0),
        ) == VisitDecision::Enter
        {
            self.enter(node);
        }
        self.leave(end);
    }
    fn begin_node(&mut self, kind: KindBits, children: ChildKinds) -> VisitDecision {
        self.next = Some(children);
        if self.skip == Some(kind) {
            VisitDecision::SkipSubtree
        } else {
            VisitDecision::Enter
        }
    }
    fn enter(&mut self, node: SyntaxNode) {
        let kind = u16::try_from(node.kind).expect("kind");
        for (depth, &owner) in self.stack.iter().rev().enumerate() {
            let root = self.nodes[owner].0.kind;
            if let Some(row) = self.grammar.iter().find(|row| u32::from(row.root) == root) {
                assert!(
                    row.descendants.contains(&kind),
                    "missing descendant {kind} under {root}"
                );
                assert!(
                    depth != 0 || row.children.contains(&kind),
                    "missing child {kind} under {root}"
                );
            }
        }
        if self.skip.is_none() {
            assert_eq!(usize::try_from(node.id), Ok(self.nodes.len()));
        }
        if let Some(&parent) = self.stack.last() {
            assert_ne!(
                self.masks[parent].0 & (1 << (node.kind % 64)),
                0,
                "{node:?}"
            );
        }
        self.masks.push(self.next.take().unwrap_or(ChildKinds(0)));
        self.stack.push(self.nodes.len());
        self.nodes.push((node, 0));
    }
    fn leave(&mut self, end: u32) {
        let at = self.stack.pop().expect("matching enter");
        self.nodes[at].1 = end;
    }
    fn requests(&mut self, _: &mut Vec<FactRequest>) -> Result<CommentDemand, WalkError> {
        assert_eq!(self.stack.len(), 0);
        self.requests += 1;
        Ok(CommentDemand::Requested)
    }
}

fn native_stream_preserves_the_grammar() {
    let log = OxcPassLog::default();
    let adapter = recording_adapter(&log);
    for (path, source) in [
        ("file.js", "a + b;"),
        (
            "file.ts",
            "interface I<T extends X> extends Y<T> { [key: string]: NS.Box<T> } type A<B> = { [call()]: B }; let v: I<A<string>>;",
        ),
        ("file.ts", "async function f() { await using x = g(); }"),
        ("file.jsx", "const C = <div title='value'/>;"),
        ("file.ts", "const {x=1}=obj; function f<T>(x:T){return x;}"),
        ("file.tsx", "const C = (p: Props) => <p>{p.name}</p>;"),
        ("file.mts", "export { x }; for (; x; y++) {}"),
        (
            "file.cts",
            "class C { static x = 1; m(@dec('x') p: string) {} }",
        ),
        ("file.mjs", "const t = `a${x}b`; import.meta;"),
        ("file.cjs", "\u{feff}// raw line\r\n/* raw block */"),
    ] {
        check_stream(&adapter, path, source);
    }
    for (path, source) in [
        ("x.ts", "let x: = 1;"),
        ("x.js", "let x: number;"),
        ("x.js", "`"),
    ] {
        let mut trace = Events::default();
        assert_eq!(
            native_visit(
                &adapter,
                &mut trace,
                path,
                source,
                &mut FileFacts::default()
            ),
            Err(WalkError::Rejected)
        );
        assert_eq!(trace.requests, 0);
    }
}

fn native_visit<Worker>(
    worker: &Worker,
    events: &mut Events,
    path: &str,
    source: &str,
    facts: &mut FileFacts,
) -> Result<SyntaxAcceptance, WalkError>
where
    Worker: SyntaxOutboundPort,
{
    Worker::Native::from((worker, events, &mut Default::default())).visit(
        path.into(),
        source.as_bytes().into(),
        TokenDemand::WithTokens,
        facts,
    )
}

fn check_stream<Worker>(adapter: &Worker, path: &str, source: &str)
where
    Worker: SyntaxOutboundPort<Projection = OxcBuffers>
        + SyntaxReadServicePort<OxcPassLog, Scratch = ParserScratch<OxcBuffers>>,
{
    let mut events = Events {
        grammar: contracts::walk().vocabulary().grammar,
        ..Events::default()
    };
    let mut facts = FileFacts::default();
    assert_eq!(
        native_visit(adapter, &mut events, path, source, &mut facts),
        Ok(SyntaxAcceptance::Accepted),
        "{path}"
    );
    assert_eq!(events.requests, 1);
    if path == "file.cjs" {
        assert_eq!(facts.comments[0].span.start, 3_u32.into());
        let bodies: Vec<_> = facts
            .comments
            .iter()
            .map(|comment| {
                source
                    .get(
                        usize::try_from(u32::from(comment.body.start)).expect("start")
                            ..usize::try_from(u32::from(comment.body.end)).expect("end"),
                    )
                    .expect("valid body")
            })
            .collect();
        assert_eq!(bodies, [" raw line", " raw block "]);
    }
    let kinds = Count::from(Node::COUNT + Token::COUNT + Extra::COUNT + PatternNode::COUNT);
    let mut tree = FileTrees::empty(&ryo_provider_fixtures::trees(QuietKit));
    let writer = tree.projected_writer(kinds, TokenDemand::WithTokens, source.len().into());
    syntax_contract::read(
        adapter,
        writer,
        &mut adapter.scratch(),
        &syntax_contract::request(source.as_bytes(), path),
    )
    .expect("valid syntax");
    let read = writer.finished();
    let mut order = vec![Position::from(0)];
    assert_eq!(events.nodes.len(), usize::from(read.element_count()));
    for (event, end) in events.nodes {
        let at = order.pop().expect("preorder");
        let kind = read.kind_of(at);
        assert_eq!(event.kind, u32::from(u16::from(kind)), "{path} {event:?}");
        assert_eq!(
            read.span_of(at),
            contracts::span(event.start, end),
            "{path} {event:?}"
        );
        assert_eq!(
            event.field,
            u32::from(u16::from(read.field_of(at))),
            "{path} {event:?}"
        );
        assert_eq!(
            event.ordinal,
            u32::from(read.ordinal_of(at)),
            "{path} {event:?}"
        );
        if path == "file.cts" && syntax_types::kind_of(kind) == Kind::Node(Node::PropertyDefinition)
        {
            assert_eq!(
                syntax_types::kind_of(event.tag.into()),
                Kind::Node(Node::TSStaticKeyword)
            );
        }
        if syntax_types::kind_of(kind) == Kind::Node(Node::BinaryExpression) {
            assert_eq!(
                syntax_types::kind_of(event.tag.into()),
                Kind::Token(Token::Punctuator)
            );
        }
        order.extend(read.children_of(at).iter().rev());
    }
}

fn arena_retains_normal_chunks_and_drops_oversized_chunks() {
    let release = recording_adapter(&OxcPassLog::default()).release();
    let mut buffers = OxcBuffers {
        allocator: Allocator::with_capacity(4096),
        ..OxcBuffers::default()
    };
    let capacity = buffers.allocator.capacity();
    assert!(capacity > 0);
    release(&mut buffers);
    assert_eq!(buffers.allocator.capacity(), capacity);
    buffers.allocator = Allocator::with_capacity(2 * ALLOCATOR_RETAIN_BYTES);
    assert!(buffers.allocator.capacity() > ALLOCATOR_RETAIN_BYTES);
    release(&mut buffers);
    assert!(buffers.allocator.capacity() <= ALLOCATOR_RETAIN_BYTES);
}

fn expression_facts_use_the_file_dialect() {
    let worker = recording_adapter(&OxcPassLog::default());
    let key = |file: &str, source: &str| {
        worker.fact(
            &mut OxcBuffers::default(),
            file.into(),
            source.as_bytes().into(),
            SyntaxProperty::ExpressionKey,
        )
    };
    assert!(matches!(key("case.ts", "<T>x"), SyntaxValue::Expression(_)));
    assert_eq!(key("case.tsx", "<T>x"), SyntaxValue::Absent);
    assert!(matches!(
        key("case.tsx", "<T />"),
        SyntaxValue::Expression(_)
    ));
    assert_eq!(key("case.ts", "<T />"), SyntaxValue::Absent);
    assert_eq!(key("case.unknown", "x"), SyntaxValue::Absent);
}

fn numeric_exact_distinguishes_rounding_from_spelling() {
    let worker = recording_adapter(&OxcPassLog::default());
    for (source, expected) in [
        ("9_007_199_254_740_992", 1_i64),
        ("9007199254740993", 0),
        ("0x20000000000001", 0),
        ("0x10", 1),
    ] {
        assert_eq!(
            worker.fact(
                &mut OxcBuffers::default(),
                "case.ts".into(),
                source.as_bytes().into(),
                SyntaxProperty::NumericExact
            ),
            SyntaxValue::Number(expected.into()),
            "{source}"
        );
    }
}

fn skipping_a_type_preserves_the_next_sibling_and_lexeme() {
    let adapter = recording_adapter(&OxcPassLog::default());
    let source = "type A<T> = { x: T }; /* after */ const value = 1;";
    let mut full = Events::default();
    let mut pruned = Events {
        skip: Some(syntax_types::kind_bits(Kind::Node(
            Node::TSTypeAliasDeclaration,
        ))),
        ..Events::default()
    };
    for events in [&mut full, &mut pruned] {
        assert_eq!(
            native_visit(
                &adapter,
                events,
                "file.ts",
                source,
                &mut FileFacts::default()
            ),
            Ok(SyntaxAcceptance::Accepted)
        );
    }
    let suffix = |events: &Events| {
        events
            .nodes
            .iter()
            .skip(1)
            .map(|(node, end)| {
                (
                    node.kind,
                    node.start,
                    *end,
                    node.ordinal,
                    node.significant,
                    node.field,
                )
            })
            .collect::<Vec<_>>()
    };
    let after = full.nodes[1].1;
    assert_eq!(
        suffix(&pruned),
        suffix(&full)
            .into_iter()
            .filter(|entry| entry.1 >= after)
            .collect::<Vec<_>>()
    );
}
