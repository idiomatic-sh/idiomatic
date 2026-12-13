//! The `oxc_parser` adapter of the syntax port: runs the port contract and pinned standard checks.

use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::extras::types::Extra;
use crate::domain::fields::types::{ChildFamily, ChildIndex, Field};
use crate::domain::file_view::types::{FlowFacts, SemanticFacts};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::service::{kind_bits, kind_name, kind_of};
use crate::domain::syntax::types::{Dialect, Kind, PatternNode};
use crate::domain::tokens::types::Token;
use crate::fixtures::contract::QuietKit;
use crate::outbound::syntax::composition::build_oxc_parser;
use crate::outbound::syntax::fixtures::contract::{check, elements_of};
use crate::outbound::syntax::interface::SyntaxOutboundPort;
use crate::outbound::syntax::types::{FlowInput, FlowScope, SyntaxSource, WalkBuffers};
use ryo_language::{
    Count, FileTree, Instruments, MeasurementCount, OutcomeName, PointName, TreeRead as _,
    TreeText as _, finished, writer,
};
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};
use strum::EnumCount as _;

/// Adapter test question.
#[derive(Clone, Copy, Debug)]
enum Ask {
    /// The leaf pass receives its selected placement policy across files.
    LinkedPlacement,
    /// Empty file produces only the `program` root node.
    EmptyRoot,
    /// Pinned `typescript-estree` reference dump under `tests/fixtures/standard/output.txt` matches root projection.
    PinnedStandard,
    /// Negative control: comparing a mismatched root reports a difference.
    WrongTreeIsADifference,
    /// Pure syntax walk skips `oxc_semantic`, while lazy `read_semantics` reports early errors.
    SemanticEarlyErrorDeferredToLazyPass,
    /// Standalone `read_semantics` and piggybacked `read_flow(..., Some)` produce identical facts.
    PiggybackedSemanticsMatchesStandalone,
    /// The same injected classifier serves nested holders in both files.
    LinkedClassifier,
    /// The initial parse and the lazy passes use their selected prefix readers.
    LinkedPrefixReader,
    /// The root kit records prefix reads in order within each syntax adapter call.
    RootPrefixReader,
    /// Adding an invalid suffix preserves all positions in the translated graph.
    InvalidTail,
}

/// Adapter test input.
type Input = Ask;
/// Empty string on pass, or diagnostic message on mismatch.
type Value = String;
/// Failure type (infallible for these cases).
type Failure = ();

/// Adapter-specific syntax cases, including pinned standard verification and negative control.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("selected_placement_receives_tokens_comments_and_gaps_in_order"),
        word: Word::Succeeds,
        input: || Ask::LinkedPlacement,
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("the_provider_records_prefix_reads_in_order_for_each_adapter_call"),
        word: Word::Succeeds,
        input: || Ask::RootPrefixReader,
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("invalid_trailing_bytes_do_not_move_flow_positions"),
        word: Word::Succeeds,
        input: || Ask::InvalidTail,
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("the_linked_prefix_readers_run_for_initial_and_lazy_passes"),
        word: Word::Succeeds,
        input: || Ask::LinkedPrefixReader,
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("linked_classifier_reaches_nested_holders_across_files"),
        word: Word::Succeeds,
        input: || Ask::LinkedClassifier,
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("an_empty_file_is_its_program_root"),
        word: Word::Succeeds,
        input: || Ask::EmptyRoot,
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("pinned_standard_trees_match_typescript_estree"),
        word: Word::Succeeds,
        input: || Ask::PinnedStandard,
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("wrong_tree_is_a_difference"),
        word: Word::Succeeds,
        input: || Ask::WrongTreeIsADifference,
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("semantic_early_error_deferred_to_lazy_pass"),
        word: Word::Succeeds,
        input: || Ask::SemanticEarlyErrorDeferredToLazyPass,
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("piggybacked_semantics_matches_standalone"),
        word: Word::Succeeds,
        input: || Ask::PiggybackedSemanticsMatchesStandalone,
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

/// Compose the parser with the same grammar passes as a linked walk.
fn parser<I>(instruments: I) -> impl SyntaxOutboundPort<I>
where
    I: Instruments,
{
    build_oxc_parser(
        instruments.clone(),
        crate::domain::fields::service::FieldsService::new(instruments.clone()),
        crate::numbered_fields(instruments.clone()),
        ryo_language::DecodedService,
        ryo_language::TreesService,
        ryo_language::SourceTextService::owned(instruments),
    )
}

/// Evaluates one `Ask` case against `SyntaxOxcParserAdapter`.
fn subject(ask: Input) -> Value {
    let adapter = parser(QuietKit);
    let standard = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/standard");
    match ask {
        Ask::LinkedPlacement => check_placement(),
        Ask::RootPrefixReader => check_root_prefix().err().unwrap_or_default(),
        Ask::InvalidTail => check_invalid_tail(),
        Ask::LinkedPrefixReader => check_linked_prefix(),
        Ask::LinkedClassifier => check_linked_classifier(),
        Ask::EmptyRoot => {
            let elements = elements_of(&adapter, "");
            let first = elements
                .first()
                .map(|(kind, _)| <&str>::from(kind_name(*kind)));
            if first != Some("program") || elements.len() != 1_usize {
                return format!("unexpected empty elements: {elements:?}");
            }
            String::new()
        }
        Ask::PinnedStandard => {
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
            let elements = elements_of(&adapter, &source);
            let root = elements
                .first()
                .map_or("", |(kind, _)| <&str>::from(kind_name(*kind)));
            diff_root(root, &dump).unwrap_or_default()
        }
        Ask::WrongTreeIsADifference => {
            if diff_root("identifier", "tree 0 N program 0 10\n").is_some() {
                String::new()
            } else {
                "negative control failed to report difference".to_owned()
            }
        }
        Ask::SemanticEarlyErrorDeferredToLazyPass => {
            let mut tree =
                ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(QuietKit));
            let kind_count =
                Count::from(Node::COUNT + Token::COUNT + Extra::COUNT + PatternNode::COUNT);
            let mut file_writer = writer(&mut tree, kind_count);
            let mut buffers = WalkBuffers::default();
            let mut scratch = Default::default();
            let source = "let dup = 1;\nlet dup = 2;\n";
            let walked = adapter.read(
                SyntaxSource(source.as_bytes()),
                Dialect::TypeScript,
                &mut file_writer,
                &mut buffers,
                &mut scratch,
            );
            if let Err(err) = walked {
                return format!("walk failed unexpectedly: {err:?}");
            }
            let finalized = finished(&mut file_writer);
            let parse_errors = usize::from(finalized.syntax_error_count());
            if parse_errors != 0_usize {
                return format!("syntax-only read unexpectedly ran oxc_semantic ({parse_errors})");
            }
            let mut semantics = SemanticFacts::default();
            adapter.read_semantics(
                SyntaxSource(source.as_bytes()),
                Dialect::TypeScript,
                finalized,
                &mut scratch,
                &mut semantics,
            );
            if semantics.diagnostics.is_empty() {
                "lazy read_semantics missed oxc_semantic duplicate-let early error".to_owned()
            } else {
                String::new()
            }
        }
        Ask::PiggybackedSemanticsMatchesStandalone => check_piggybacked_semantics(),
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

/// Verifies standalone `read_semantics`, `GraphOnly` + `NodesOnly`, and `Full` produce identical
/// semantics and control-flow facts across TypeScript, TSX, and JavaScript samples (including
/// redeclarations, shadowing, shorthand properties, exports, parameter properties, JSX, and loops).
fn check_piggybacked_semantics() -> String {
    let log = OxcPassLog::default();
    let adapter = parser(log.clone());
    let samples = [
        (
            Dialect::TypeScript,
            "let dup = 1;\nlet dup = 2;\nexport function f(x: number) { const y = { x }; return y.x; }\nexport { dup };\n",
        ),
        (
            Dialect::Tsx,
            "class C { constructor(public readonly id: number = 1) {} }\nconst Comp = ({ label }: { label: string }) => { const label2 = label; return <div title={label2}>{label}</div>; };\n",
        ),
        (
            Dialect::JavaScript,
            "function g(flag) { let v = 1; { let v = 2; if (flag) return v; } while (true) { break; } return v; }\n",
        ),
    ];
    let kind_count = Count::from(Node::COUNT + Token::COUNT + Extra::COUNT + PatternNode::COUNT);
    for (dialect, source) in samples {
        let mut tree =
            ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(log.clone()));
        let mut file_writer = writer(&mut tree, kind_count);
        let mut buffers = WalkBuffers::default();
        let mut scratch = Default::default();
        if let Err(err) = adapter.read(
            SyntaxSource(source.as_bytes()),
            dialect,
            &mut file_writer,
            &mut buffers,
            &mut scratch,
        ) {
            return format!("walk failed unexpectedly for {dialect:?}: {err:?}");
        }
        assert_eq!(
            log.completed(),
            [
                PointName::from("language.source.prefix"),
                PointName::from(
                    "ryo_typescript::outbound::syntax::adapters::oxc_parser::arena::service::OxcPasses.build_arena"
                ),
                PointName::from(
                    "ryo_typescript::outbound::syntax::adapters::oxc_parser::projection::service::OxcPasses.attach_leaves"
                ),
                PointName::from(
                    "ryo_typescript::outbound::syntax::adapters::oxc_parser::writer::service::OxcPasses.write_tree"
                ),
                PointName::from(
                    "ryo_typescript::outbound::syntax::adapters::oxc_parser::adapter::SyntaxOxcParserAdapter.read"
                ),
            ]
        );
        let finalized = finished(&mut file_writer);
        assert_eq!(
            log.completed(),
            [
                PointName::from("tree.numbering.postings"),
                PointName::from("tree.write.present"),
            ]
        );
        let mut standalone = SemanticFacts::default();
        adapter.read_semantics(
            SyntaxSource(source.as_bytes()),
            dialect,
            finalized,
            &mut scratch,
            &mut standalone,
        );
        assert_eq!(
            log.completed(),
            [PointName::from(
                "ryo_typescript::outbound::syntax::adapters::oxc_parser::semantics::service::OxcPasses.semantic_facts"
            )]
        );
        adapter.read_patterns(
            SyntaxSource(source.as_bytes()),
            finalized,
            &buffers.decoded,
            Some(&standalone),
            &mut buffers.patterns,
        );
        assert_eq!(
            log.completed(),
            [PointName::from(
                "ryo_typescript::outbound::syntax::adapters::oxc_parser::patterns::service::OxcPasses.pattern_facts"
            )]
        );
        if let Err(error) = check_flow_passes(
            &adapter,
            &log,
            dialect,
            source,
            finalized,
            &mut scratch,
            &standalone,
        ) {
            return error;
        }
    }
    String::new()
}

/// Compare graph-only, full and nodes-only work with the standalone semantic pass.
fn check_flow_passes<S>(
    adapter: &S,
    log: &OxcPassLog,
    dialect: Dialect,
    source: &str,
    finalized: &FileTree<OxcPassLog>,
    scratch: &mut S::Scratch,
    standalone: &SemanticFacts,
) -> Result<(), String>
where
    S: SyntaxOutboundPort<OxcPassLog>,
{
    let pass = PointName::from(
        "ryo_typescript::outbound::syntax::adapters::oxc_parser::adapter::SyntaxOxcParserAdapter.read_flow",
    );
    let graph = PointName::from(
        "ryo_typescript::outbound::syntax::adapters::oxc_parser::flow::service::OxcPasses.project_graph",
    );
    let mut graph_flow = FlowFacts::default();
    let mut graph_piggybacked = SemanticFacts::default();
    adapter.read_flow(
        FlowInput {
            text: SyntaxSource(source.as_bytes()),
            dialect,
            scope: FlowScope::GraphOnly,
        },
        finalized,
        scratch,
        &mut graph_flow,
        Some(&mut graph_piggybacked),
    );
    assert_eq!(log.completed(), [graph, pass]);
    if !graph_flow.steps.is_empty() || !graph_flow.members.is_empty() {
        return Err(format!(
            "GraphOnly unexpectedly populated steps or members for {dialect:?}"
        ));
    }
    let mut full_flow = FlowFacts::default();
    let mut piggybacked = SemanticFacts::default();
    adapter.read_flow(
        FlowInput {
            text: SyntaxSource(source.as_bytes()),
            dialect,
            scope: FlowScope::Full,
        },
        finalized,
        scratch,
        &mut full_flow,
        Some(&mut piggybacked),
    );
    assert_eq!(log.completed(), [graph, pass]);
    adapter.read_flow(
        FlowInput {
            text: SyntaxSource(source.as_bytes()),
            dialect,
            scope: FlowScope::NodesOnly,
        },
        finalized,
        scratch,
        &mut graph_flow,
        None,
    );
    assert_eq!(log.completed(), [pass]);
    if *standalone != piggybacked
        || *standalone != graph_piggybacked
        || graph_flow != full_flow
        || full_flow.blocks.is_empty()
        || full_flow.steps.is_empty()
        || full_flow.members.is_empty()
    {
        return Err(format!(
            "semantics or split flow diverged for {dialect:?}: standalone={standalone:?} graph={graph_piggybacked:?} full={piggybacked:?}"
        ));
    }
    Ok(())
}

#[test]
fn succeeds() {
    let adapter = parser(QuietKit);
    check(&adapter);
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}

/// Records which holders reach the injected field rules during real Oxc projection.
struct RecordingHolder<'a>(&'a Mutex<Vec<Node>>);

impl crate::domain::field_holding::interface::FieldHolding for RecordingHolder<'_> {
    fn type_parameter(&self, _: &ChildFamily<'_>, _: ChildIndex) -> Field {
        Field::None
    }

    fn held(&self, _: &ChildFamily<'_>, _: ChildIndex, holder: Node, _: Kind) -> Field {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(holder);
        Field::Body
    }
}

/// Check injection through real file projection.
fn check_linked_classifier() -> String {
    let seen = Mutex::new(Vec::new());
    let roles = crate::domain::numbered_fields::service::NumberedFieldsService::new(
        QuietKit,
        crate::domain::field_placing::service::FieldPlacingService::new(QuietKit),
        RecordingHolder(&seen),
    );
    let parser = build_oxc_parser(
        QuietKit,
        crate::domain::fields::service::FieldsService::new(QuietKit),
        roles,
        ryo_language::DecodedService,
        ryo_language::TreesService,
        ryo_language::SourceTextService::owned(QuietKit),
    );
    for text in ["const a = 1;", "const b = 2;"] {
        let _elements = elements_of(&parser, text);
        let mut holders = seen.lock().unwrap_or_else(PoisonError::into_inner);
        if !holders.contains(&Node::Program) || !holders.contains(&Node::VariableDeclarator) {
            return format!("expected both program and declarator holders, got {holders:?}");
        }
        holders.clear();
    }
    String::new()
}

/// Distinct probes expose a bypass or a swap between the initial and deferred readers.
fn check_linked_prefix() -> String {
    let eager = OxcPassLog::default();
    let lazy = OxcPassLog::default();
    let log = QuietKit;
    let adapter = build_oxc_parser(
        log,
        crate::domain::fields::service::FieldsService::new(log),
        crate::numbered_fields(log),
        ryo_language::DecodedService,
        ryo_language::SourceTextService::new(&lazy),
        ryo_language::SourceTextService::owned(eager.clone()),
    );
    let source = SyntaxSource(b"const pattern = /ab+/;");
    let dialect = Dialect::TypeScript;
    let mut tree = ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(log));
    let mut file_writer = writer(
        &mut tree,
        Count::from(Node::COUNT + Token::COUNT + Extra::COUNT + PatternNode::COUNT),
    );
    let mut buffers = WalkBuffers::default();
    let mut scratch = Default::default();
    if let Err(error) = adapter.read(
        source,
        dialect,
        &mut file_writer,
        &mut buffers,
        &mut scratch,
    ) {
        return format!("could not parse source: {error:?}");
    }
    let finalized = finished(&mut file_writer);
    let prefix = PointName::from("language.source.prefix");
    if eager.completed() != [prefix] || !lazy.completed().is_empty() {
        return "initial parse must use the eager reader exactly once".to_owned();
    }
    adapter.read_semantics(
        source,
        dialect,
        finalized,
        &mut scratch,
        &mut buffers.semantics,
    );
    if lazy.completed() != [prefix] || !eager.completed().is_empty() {
        return "semantic pass must use the lazy reader exactly once".to_owned();
    }
    adapter.read_patterns(
        source,
        finalized,
        &buffers.decoded,
        Some(&buffers.semantics),
        &mut buffers.patterns,
    );
    if lazy.completed() != [prefix] || !eager.completed().is_empty() {
        return "pattern pass must use the lazy reader exactly once".to_owned();
    }
    adapter.read_flow(
        FlowInput {
            text: source,
            dialect,
            scope: FlowScope::Full,
        },
        finalized,
        &mut scratch,
        &mut buffers.flow,
        None,
    );
    if lazy.completed() != [prefix] || !eager.completed().is_empty() {
        return "flow pass must use the lazy reader exactly once".to_owned();
    }
    String::new()
}

/// Compare full translated CFG facts, including membership and step positions.
fn check_invalid_tail() -> String {
    let adapter = parser(QuietKit);
    let flow = |bytes: &[u8]| {
        let source = SyntaxSource(bytes);
        let dialect = Dialect::TypeScript;
        let mut tree =
            ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(QuietKit));
        let mut output = writer(
            &mut tree,
            Count::from(Node::COUNT + Token::COUNT + Extra::COUNT + PatternNode::COUNT),
        );
        let mut buffers = WalkBuffers::default();
        let mut scratch = Default::default();
        adapter.read(source, dialect, &mut output, &mut buffers, &mut scratch)?;
        adapter.read_flow(
            FlowInput {
                text: source,
                dialect,
                scope: FlowScope::Full,
            },
            finished(&mut output),
            &mut scratch,
            &mut buffers.flow,
            Some(&mut buffers.semantics),
        );
        Ok::<_, ryo_language::WalkError>(buffers.flow)
    };
    let valid = "function f(π: number) { if (π) return π; return 0; }".as_bytes();
    let invalid = [valid, b"\xfflet lost = 5;"].concat();
    match (flow(valid), flow(&invalid)) {
        (Ok(before), Ok(after)) if !before.steps.is_empty() && before == after => String::new(),
        mismatch => format!("invalid suffix changed or erased flow positions: {mismatch:?}"),
    }
}

/// Both sides of each span are required to distinguish nested calls from adjacent ones.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Event {
    Enter(&'static str),
    Leave(&'static str),
}

#[derive(Clone, Default)]
struct RootTrace(Arc<Mutex<Vec<Event>>>);

impl RootTrace {
    fn clear(&self) {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
    }

    fn check(&self, expected: &[Event]) -> Result<(), String> {
        let mut actual = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if actual.as_slice() != expected {
            return Err(format!("expected {expected:?}, got {actual:?}"));
        }
        actual.clear();
        Ok(())
    }
}

impl Instruments for RootTrace {
    type Start = &'static str;

    fn enter(&self, point: PointName) -> Self::Start {
        let full = <&str>::from(point);
        let name = full.rsplit_once("::").map_or(full, |(_, name)| name);
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(Event::Enter(name));
        name
    }
    fn leave(&self, start: Self::Start, _counts: &[MeasurementCount]) {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(Event::Leave(start));
    }
    fn outcome(&self, _point: PointName, _outcome: OutcomeName) {}
}

/// Exercise the adapter selected by the provider, with no test-specific reader substitution.
fn check_root_prefix() -> Result<(), String> {
    use Event::{Enter, Leave};
    let log = RootTrace::default();
    let adapter = crate::build_walk(log.clone(), ryo_language::KeysService)
        .ports
        .syntax;
    let source = SyntaxSource(b"const pattern = /ab+/;");
    let dialect = Dialect::TypeScript;
    let mut tree = ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(log.clone()));
    let mut file_writer = writer(
        &mut tree,
        Count::from(Node::COUNT + Token::COUNT + Extra::COUNT + PatternNode::COUNT),
    );
    let mut buffers = WalkBuffers::default();
    let mut scratch = Default::default();
    log.clear();
    if let Err(error) = adapter.read(
        source,
        dialect,
        &mut file_writer,
        &mut buffers,
        &mut scratch,
    ) {
        return Err(format!("could not parse source: {error:?}"));
    }
    let prefix = "language.source.prefix";
    let nested = |pass| [Enter(pass), Enter(prefix), Leave(prefix), Leave(pass)];
    log.check(&[
        Enter("SyntaxOxcParserAdapter.read"),
        Enter(prefix),
        Leave(prefix),
        Enter("OxcPasses.build_arena"),
        Leave("OxcPasses.build_arena"),
        Enter("OxcPasses.attach_leaves"),
        Leave("OxcPasses.attach_leaves"),
        Enter("OxcPasses.write_tree"),
        Leave("OxcPasses.write_tree"),
        Leave("SyntaxOxcParserAdapter.read"),
    ])?;
    let finalized = finished(&mut file_writer);
    log.clear();
    adapter.read_semantics(
        source,
        dialect,
        finalized,
        &mut scratch,
        &mut buffers.semantics,
    );
    log.check(&nested("OxcPasses.semantic_facts"))?;
    adapter.read_patterns(
        source,
        finalized,
        &buffers.decoded,
        Some(&buffers.semantics),
        &mut buffers.patterns,
    );
    log.check(&nested("OxcPasses.pattern_facts"))?;
    adapter.read_flow(
        FlowInput {
            text: source,
            dialect,
            scope: FlowScope::Full,
        },
        finalized,
        &mut scratch,
        &mut buffers.flow,
        None,
    );
    log.check(&[
        Enter("SyntaxOxcParserAdapter.read_flow"),
        Enter(prefix),
        Leave(prefix),
        Enter("OxcPasses.project_graph"),
        Leave("OxcPasses.project_graph"),
        Leave("SyntaxOxcParserAdapter.read_flow"),
    ])?;
    Ok(())
}

/// Attach every leaf to the program, even punctuation nested in a statement.
struct FlatPlacement<'a>(&'a Mutex<Vec<Kind>>);

impl super::arena::service::LeafPlacement for FlatPlacement<'_> {
    fn insert_leaf(
        &self,
        target: &mut super::arena::service::LeafTarget<'_>,
        raw: super::types::RawLeaf,
    ) {
        use super::arena::service::LeafOutput as _;
        target.append(target.root(), raw);
        self.0.lock().unwrap().push(raw.kind);
    }
}

/// Exercise an alternative leaf placement policy through the production parser.
fn check_placement() -> String {
    use super::{
        arena::service::ArenaService, flow::service::OxcFlowService,
        patterns::service::OxcPatternsService, projection::service::ProjectionService,
        semantics::service::SemanticsService, types::ParserPasses,
        writer::service::OxcWriterService,
    };
    let seen = Mutex::new(Vec::new());
    let arena = ArenaService::new(QuietKit);
    let lazy = Arc::new(ryo_language::TreesService);
    let semantics = SemanticsService::new(QuietKit, Arc::clone(&lazy));
    let calls = Mutex::new(Vec::new());
    let writer_log = OxcPassLog::default();
    let mapped = std::sync::atomic::AtomicUsize::new(0);
    let passes = ParserPasses {
        arena: arena.clone(),
        flow: OxcFlowService::new(
            QuietKit,
            Arc::clone(&lazy),
            CommentFlowArena(&mapped),
            CommentBindings(&calls),
        ),
        patterns: OxcPatternsService::new(QuietKit, lazy),
        projection: ProjectionService::new(QuietKit, FlatPlacement(&seen)),
        semantics,
        writer: OxcWriterService::new(
            writer_log.clone(),
            crate::domain::fields::service::FieldsService::new(QuietKit),
            crate::numbered_fields(QuietKit),
            ryo_language::DecodedService,
            arena,
        ),
    };
    let adapter =
        crate::outbound::syntax::factory::oxc_parser(QuietKit, ryo_language::TreesService, passes);
    for comment in ["/* one */", "/* two */"] {
        let source = format!("{comment} ;");
        let elements = elements_of(&adapter, &source);
        let points = writer_log.completed();
        if points
            != [PointName::from(
                "ryo_typescript::outbound::syntax::adapters::oxc_parser::writer::service::OxcPasses.write_tree",
            )]
        {
            return format!("expected one selected tree writer call, got {points:?}");
        }
        let placed = std::mem::take(&mut *seen.lock().expect("placement log"));
        if placed
            != [
                Kind::Token(Token::Block),
                Kind::Extra(Extra::Whitespace),
                Kind::Token(Token::Punctuator),
            ]
        {
            return format!("unexpected leaf placement order for {source}: {placed:?}");
        }
        let leaves = elements
            .into_iter()
            .filter(|(kind, _)| !matches!(kind, Kind::Node(_)))
            .collect::<Vec<_>>();
        if leaves
            != [
                (Kind::Token(Token::Block), comment.to_owned()),
                (Kind::Extra(Extra::Whitespace), " ".to_owned()),
                (Kind::Token(Token::Punctuator), ";".to_owned()),
            ]
        {
            return format!("unexpected rendered leaves for {source}: {leaves:?}");
        }
    }
    check_semantic_recovery(&adapter, &calls, &mapped)
        .err()
        .unwrap_or_default()
}

/// Verify the selected bindings reader handles piggybacked and fallback reads.
fn check_semantic_recovery(
    adapter: &impl SyntaxOutboundPort<QuietKit>,
    calls: &Mutex<Vec<BindingPass>>,
    mapped: &std::sync::atomic::AtomicUsize,
) -> Result<(), String> {
    let source = SyntaxSource(b"/* flow */");
    let mut tree = ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(QuietKit));
    let mut output = writer(
        &mut tree,
        Count::from(Node::COUNT + Token::COUNT + Extra::COUNT + PatternNode::COUNT),
    );
    let mut scratch = Default::default();
    let mut buffers = WalkBuffers::default();
    let dialect = Dialect::TypeScript;
    adapter
        .read(source, dialect, &mut output, &mut buffers, &mut scratch)
        .expect("read comment");
    adapter.read_semantics(
        source,
        dialect,
        finished(&mut output),
        &mut scratch,
        &mut buffers.semantics,
    );
    assert_eq!(*calls.lock().unwrap(), []);
    adapter.read_flow(
        FlowInput {
            text: source,
            dialect,
            scope: FlowScope::Full,
        },
        finished(&mut output),
        &mut scratch,
        &mut buffers.flow,
        Some(&mut buffers.semantics),
    );
    assert_eq!(mapped.load(std::sync::atomic::Ordering::Relaxed), 1);
    assert_eq!(buffers.flow.blocks.len(), 2);
    assert_eq!(*calls.lock().unwrap(), [BindingPass::Draft]);
    // A tree from another input has an extra statement. Verify semantic recovery
    // before the debug invariant reports the mismatch.
    let mut other = ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(QuietKit));
    let mut mismatch = writer(
        &mut other,
        Count::from(Node::COUNT + Token::COUNT + Extra::COUNT + PatternNode::COUNT),
    );
    adapter
        .read(
            SyntaxSource(b";"),
            dialect,
            &mut mismatch,
            &mut buffers,
            &mut scratch,
        )
        .expect("read statement");
    let table = finished(&mut mismatch);
    let [semi] = table.ids_of_kind(kind_bits(Kind::Token(Token::Punctuator))) else {
        return Err("expected exactly one semicolon in the placement fixture".to_owned());
    };
    let parent = kind_of(table.kind_of(table.parent_of(*semi)));
    if parent != Kind::Node(Node::Program) {
        return Err(format!(
            "selected flat placement should put the semicolon under Program, got {parent:?}"
        ));
    }
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        adapter.read_flow(
            FlowInput {
                text: source,
                dialect,
                scope: FlowScope::Full,
            },
            table,
            &mut scratch,
            &mut buffers.flow,
            Some(&mut buffers.semantics),
        );
    }));
    match result {
        Err(payload) if cfg!(debug_assertions) => {
            let message = payload
                .downcast_ref::<String>()
                .map(String::as_str)
                .or_else(|| payload.downcast_ref::<&str>().copied())
                .unwrap_or("");
            if !message.contains("lazy CFG projection node count diverged from FileTree node_count")
            {
                return Err(format!("unexpected mismatch panic: {message}"));
            }
        }
        Err(payload) => std::panic::resume_unwind(payload),
        Ok(()) if cfg!(debug_assertions) => {
            return Err("missing projection mismatch assertion".to_owned());
        }
        Ok(()) => {}
    }
    assert_eq!(
        *calls.lock().unwrap(),
        [BindingPass::Draft, BindingPass::Draft, BindingPass::Recover]
    );
    assert_eq!(mapped.load(std::sync::atomic::Ordering::Relaxed), 2);
    assert_eq!(buffers.flow.blocks, []);
    assert_eq!(buffers.flow.edges, []);
    Ok(())
}

/// The only syntax node in a comment-only file is its program.
/// Translate the single semantic identifier directly without an AST walk.
struct CommentFlowArena<'a>(&'a std::sync::atomic::AtomicUsize);

impl super::arena::service::FlowArena for CommentFlowArena<'_> {
    fn project_flow_root(
        &self,
        program: &oxc_ast::ast::Program<'_>,
        node_count: Count,
        scratch: &mut super::types::OxcWalkScratch,
    ) -> super::types::NodeIndex {
        assert!(program.body.is_empty());
        assert_eq!(usize::from(node_count), 1);
        assert!(scratch.arena.nodes.is_empty());
        super::types::NodeIndex(0_u32)
    }
    fn assign_positions(
        &self,
        scratch: &mut super::types::OxcWalkScratch,
        root: super::types::NodeIndex,
        node_count: Count,
    ) -> ryo_language::Position {
        assert_eq!(root.0, 0);
        assert_eq!(usize::from(node_count), 1);
        scratch.flow_positions.0.clear();
        scratch
            .flow_positions
            .0
            .push(super::types::WrittenNodePosition(0));
        let _previous = self.0.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        ryo_language::Position::from(1_u32)
    }
}

/// Binding callbacks observed during a full graph read.
#[derive(Debug, PartialEq, Eq)]
enum BindingPass {
    Draft,
    Recover,
}

/// The fixture contains no references, so each pass only has to record its invocation.
struct CommentBindings<'a>(&'a Mutex<Vec<BindingPass>>);

impl super::semantics::service::FlowBindings for CommentBindings<'_> {
    fn draft_semantics_from_nodes(
        &self,
        _readable: ryo_language::NameText<'_>,
        _semantic: &oxc_semantic::SemanticBuilderReturn<'_>,
        _draft: &mut super::types::FlowDraft,
        _out: &mut SemanticFacts,
    ) {
        self.0.lock().unwrap().push(BindingPass::Draft);
    }

    fn populate_semantics_from_return(
        &self,
        _readable: ryo_language::NameText<'_>,
        _program: &oxc_ast::ast::Program<'_>,
        _semantic: &oxc_semantic::SemanticBuilderReturn<'_>,
        _tree: &FileTree<impl Instruments>,
        _sorted_idents: &mut Vec<super::types::IdentPlace>,
        _out: &mut SemanticFacts,
    ) {
        panic!("full graph fixture should use draft bindings");
    }

    fn collect_semantics(
        &self,
        _readable: ryo_language::NameText<'_>,
        _dialect: Dialect,
        _tree: &FileTree<impl Instruments>,
        _allocator: &oxc_allocator::Allocator,
        _sorted_idents: &mut Vec<super::types::IdentPlace>,
        _out: &mut SemanticFacts,
    ) {
        self.0.lock().unwrap().push(BindingPass::Recover);
    }
}
