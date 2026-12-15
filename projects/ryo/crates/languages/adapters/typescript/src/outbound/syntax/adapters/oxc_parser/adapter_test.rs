//! The `oxc_parser` adapter of the syntax port: runs the port contract and pinned standard checks.
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::extras::types::Extra;
use crate::domain::file_view::interface::{LazyFactsServicePort, ScriptParserServicePort};
use crate::domain::file_view::types::{
    FlowFacts, FlowInput, FlowScope, ParserScratch, ScriptInput, SemanticFacts,
};
use crate::domain::nodes::types::Node;
use crate::domain::syntax::types as syntax_types;
use crate::domain::syntax::types::{Dialect, PatternNode};
use crate::domain::tokens::types::Token;
use crate::fixtures::contract::QuietKit;
use ryo_language::{
    ByteSlice, Count, FileColumns, FileSummary, FileTrees, Instruments, LosslessTreesService,
    MeasurementCount, OutcomeName, PointName, ProjectInputsServicePort as _, SourceTextService,
    TreeRead,
};
use ryo_replay::PointProbe;
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};
use strum::EnumCount as _;

/// Adapter test question.
#[derive(Clone, Copy, Debug)]
enum Ask {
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

/// Evaluates one `Ask` case against `SyntaxOxcParserAdapter`.
fn subject(ask: Input) -> Value {
    let adapter = super::factory::new(
        QuietKit,
        ryo_language::factory::new(QuietKit).decoded(),
        crate::fixtures::contracts::numbered_fields(QuietKit),
        LosslessTreesService,
        LosslessTreesService,
    );
    let standard = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/standard");
    match ask {
        Ask::EmptyRoot => {
            let elements = crate::outbound::syntax::fixtures::contract::elements_of(&adapter, "");
            let first = elements
                .first()
                .map(|(kind, _)| <&str>::from(syntax_types::kind_name(*kind)));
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
            let elements =
                crate::outbound::syntax::fixtures::contract::elements_of(&adapter, &source);
            let root = elements
                .first()
                .map_or("", |(kind, _)| <&str>::from(syntax_types::kind_name(*kind)));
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
            let mut tree = FileTrees::empty(&ryo_language::testing::trees::factory::new(QuietKit));
            let kind_count =
                Count::from(Node::COUNT + Token::COUNT + Extra::COUNT + PatternNode::COUNT);
            let file_writer = TreeRead::writer(&mut tree, kind_count);
            let mut scratch = ParserScratch::default();
            let source = "let dup = 1;\nlet dup = 2;\n";
            let walked = crate::outbound::syntax::fixtures::contract::read(
                &adapter,
                &mut *file_writer,
                &mut scratch,
                &crate::outbound::syntax::fixtures::contract::request(
                    source.as_bytes(),
                    "sample.ts",
                ),
            );
            if let Err(err) = walked {
                return format!("walk failed unexpectedly: {err:?}");
            }
            let finalized = TreeRead::finished(file_writer).as_ref();
            let parse_errors = usize::from(FileSummary::from(finalized).errors);
            if parse_errors != 0_usize {
                return format!("syntax-only read unexpectedly ran oxc_semantic ({parse_errors})");
            }
            let mut semantics = SemanticFacts::default();
            adapter.read_semantics(
                ScriptInput {
                    text: ByteSlice::from(source.as_bytes()),
                    dialect: Dialect::TypeScript,
                },
                finalized,
                &mut scratch.projection,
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
        let mut tree = FileTrees::empty(&ryo_language::testing::trees::factory::new(log.clone()));
        let file_writer = TreeRead::writer(&mut tree, kind_count);
        let mut scratch = ParserScratch::default();
        if let Err(err) = crate::outbound::syntax::fixtures::contract::read(
            &adapter,
            &mut *file_writer,
            &mut scratch,
            &crate::outbound::syntax::fixtures::contract::request(source.as_bytes(), path),
        ) {
            return format!("walk failed unexpectedly for {dialect:?}: {err:?}");
        }
        assert_eq!(
            log.completed(),
            [
                PointName::from("tree.trees.empty"),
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
        let finalized = TreeRead::finished(file_writer).as_ref();
        assert_eq!(
            log.completed(),
            [
                PointName::from("tree.numbering.postings"),
                PointName::from("tree.write.present"),
            ]
        );
        let mut standalone = SemanticFacts::default();
        let script = ScriptInput {
            text: ByteSlice::from(source.as_bytes()),
            dialect,
        };
        adapter.read_semantics(script, finalized, &mut scratch.projection, &mut standalone);
        assert_eq!(
            log.completed(),
            [PointName::from(
                "ryo_typescript::outbound::syntax::adapters::oxc_parser::semantics::service::OxcPasses.semantic_facts"
            )]
        );
        adapter.read_patterns(
            script.text,
            finalized,
            &scratch.walk.decoded,
            Some(&standalone),
            &mut scratch.walk.patterns,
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
            script,
            finalized,
            &mut scratch.projection,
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
    script: ScriptInput<'_>,
    finalized: &FileColumns,
    scratch: &mut S::Projection,
    standalone: &SemanticFacts,
) -> Result<(), String>
where
    S: LazyFactsServicePort,
{
    let dialect = script.dialect;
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
            script,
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
            script,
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
            script,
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
    flow_uses_its_own_source_reader();
    let adapter = super::factory::new(
        QuietKit,
        ryo_language::factory::new(QuietKit).decoded(),
        crate::fixtures::contracts::numbered_fields(QuietKit),
        LosslessTreesService,
        LosslessTreesService,
    );
    crate::outbound::syntax::fixtures::contract::check(&adapter);
    let log = OxcPassLog::default();
    let formatter =
        "ryo_language::author::concepts::decoded::service::Binary64Writer.binary64_text";
    let point = PointProbe::new(formatter);
    let measured = super::factory::new(
        QuietKit,
        ryo_language::factory::new(point.worker().at_point(formatter)).decoded(),
        crate::fixtures::contracts::numbered_fields(QuietKit),
        SourceTextService::owned(log.clone()),
        LosslessTreesService,
    );
    let sample = "const café = 1;";
    assert_eq!(
        point
            .verify_once(|| crate::outbound::syntax::fixtures::contract::elements_of(
                &measured, sample
            ))
            .expect("the selected decoder formats the one numeric literal"),
        crate::outbound::syntax::fixtures::contract::elements_of(&adapter, sample)
    );
    assert_eq!(log.completed(), [PointName::from("language.source.prefix")]);
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}

/// Invert the two reader selections to check the flow read independently.
fn flow_uses_its_own_source_reader() {
    let log = OxcPassLog::default();
    let adapter = super::factory::new(
        QuietKit,
        ryo_language::factory::new(QuietKit).decoded(),
        crate::fixtures::contracts::numbered_fields(QuietKit),
        LosslessTreesService,
        SourceTextService::owned(log.clone()),
    );
    let mut tree = FileTrees::empty(&ryo_language::testing::trees::factory::new(QuietKit));
    let kind_count = Count::from(Node::COUNT + Token::COUNT + Extra::COUNT + PatternNode::COUNT);
    let file_writer = TreeRead::writer(&mut tree, kind_count);
    let mut scratch = ParserScratch::default();
    let source = b"const n = 1;";
    crate::outbound::syntax::fixtures::contract::read(
        &adapter,
        &mut *file_writer,
        &mut scratch,
        &crate::outbound::syntax::fixtures::contract::request(source, "sample.ts"),
    )
    .expect("parse valid TypeScript");
    assert_eq!(log.completed(), Vec::<PointName>::new());

    adapter.read_flow(
        FlowInput {
            script: ScriptInput {
                text: ByteSlice::from(source.as_slice()),
                dialect: Dialect::TypeScript,
            },
            scope: FlowScope::GraphOnly,
        },
        TreeRead::finished(file_writer).as_ref(),
        &mut scratch.projection,
        &mut FlowFacts::default(),
        None,
    );
    assert_eq!(log.completed(), [PointName::from("language.source.prefix")]);
}

/// Bind the source reader and parser passes to the same recorder.
fn recording_adapter(log: &OxcPassLog) -> impl ScriptParserServicePort<OxcPassLog> {
    let reader = SourceTextService::owned(log.clone());
    super::factory::new(
        log.clone(),
        ryo_language::factory::new(log.clone()).decoded(),
        crate::fixtures::contracts::numbered_fields(log.clone()),
        reader,
        LosslessTreesService,
    )
}
