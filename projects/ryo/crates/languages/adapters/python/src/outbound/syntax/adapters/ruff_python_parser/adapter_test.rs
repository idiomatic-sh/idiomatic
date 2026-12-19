//! The `ruff_python_parser` adapter of the syntax port: runs the port contract and standard checks.
use super::passes::options as options_service;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::language::types::PythonSourceKind;
use crate::domain::model_view::types::PythonScratch;
use crate::domain::node::types::{ChildField, Placed};
use crate::domain::node_fields::interface::NodeFieldsServicePort;
use crate::domain::string_annotations::interface::StringAnnotationsServicePort;
use crate::domain::syntax::types as syntax_types;
use crate::fixtures::contract::QuietKit;
use crate::outbound::syntax::interface::ParsedModuleServicePort as _;
use crate::outbound::syntax::interface::SyntaxOutboundPort;
use crate::settings::{PythonTargetVersion, Settings};
use ruff_python_ast::{AnyNodeRef, ModModule, PythonVersion};
use ryo_language::Count;
use ryo_language::Instruments;
use ryo_language::MeasurementCount;
use ryo_language::OutcomeName;
use ryo_language::PointName;
use ryo_language::TreeReadServicePort as TreeRead;
use ryo_language::TreesServicePort as _;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_read::interface::ReadServicePort as _;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Adapter test question.
#[derive(Clone, Copy, Debug)]
enum Input {
    /// The active target controls unsupported syntax in the parser.
    ConfiguredTargets,
    /// Both the module and its embedded annotation use the injected field projection.
    SelectedProjection,
    /// Empty file produces only the `Module` root node.
    EmptyRoot,
    /// One module parse per request, including syntax recovery.
    RecoveredModule,
    /// Every pinned standard file exists under `tests/fixtures/standard` and parses cleanly.
    PinnedStandard,
    /// Negative control: comparing a mismatched tree reports a difference.
    WrongTreeIsADifference,
}

/// `CPython` standard-library dumps pinned for this provider.
const STANDARD: &str = "tests/fixtures/standard";
/// Empty string on pass, or diagnostic message on mismatch.
type Value = String;
/// Failure type (infallible for these cases).
type Failure = ();

/// Adapter-specific syntax cases, including pinned standard verification and negative control.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("module_and_embedded_annotation_use_the_selected_field_projection"),
        word: Word::Succeeds,
        input: || Input::SelectedProjection,
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("module_options_apply_the_configured_target_to_type_aliases"),
        word: Word::Succeeds,
        input: || Input::ConfiguredTargets,
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("recovery_keeps_the_following_definition_without_reparsing"),
        word: Word::Succeeds,
        input: || Input::RecoveredModule,
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("an_empty_file_is_its_module_root"),
        word: Word::Succeeds,
        input: || Input::EmptyRoot,
        expect: Expect::Value(String::new()),
    },
    Case {
        name: CaseName("pinned_standard_trees_match_cpython_ast"),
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
];

/// Compares root kind of `actual` against expected root kind name from a `CPython` AST dump.
fn diff_root(actual_root: &str, dump: &str) -> Option<String> {
    let expected_root = dump.split('(').next().unwrap_or_default().trim();
    if actual_root.eq_ignore_ascii_case(expected_root) {
        None
    } else {
        Some(format!("expected {expected_root}, got {actual_root}"))
    }
}

/// Count completed whole-file parses at the production measurement point.
#[derive(Clone, Default)]
struct ParseLog {
    /// Completed module parses.
    modules: Arc<AtomicUsize>,
    /// Completed parser visits.
    visits: Arc<AtomicUsize>,
}

impl Instruments for ParseLog {
    type Start = PointName;
    fn enter(&self, point: PointName) -> Self::Start {
        point
    }
    fn leave(&self, start: Self::Start, _counts: &[MeasurementCount]) {
        if start
            == PointName::from(
                "ryo_python::outbound::syntax::adapters::ruff_python_parser::adapter::SyntaxRuffPythonParserAdapter.read",
            )
        {
            let _previous = self.visits.fetch_add(1, Ordering::Relaxed);
        }
        if start
            == PointName::from(
                "ryo_python::outbound::syntax::adapters::ruff_python_parser::passes::walk::RuffPasses.parse_module",
            )
        {
            let _previous = self.modules.fetch_add(1, Ordering::Relaxed);
        }
    }
    fn outcome(&self, _point: PointName, _outcome: OutcomeName) {}
}

/// Bind both projections to the parser recorder.
fn node_fields(kit: impl Instruments) -> impl NodeFieldsServicePort + Send + Sync + 'static {
    crate::domain::node_fields::factory::new(
        kit.clone(),
        crate::domain::expression_fields::factory::new(kit),
    )
}

/// Evaluates one `Input` case against `SyntaxRuffPythonParserAdapter`.
fn subject(ask: Input) -> Value {
    let adapter = default_parser();
    let standard = Path::new(env!("CARGO_MANIFEST_DIR")).join(STANDARD);
    match ask {
        Input::SelectedProjection => check_selected_projection(),
        Input::ConfiguredTargets => {
            for (target, expected, unsupported) in [
                (PythonTargetVersion::Py37, PythonVersion::PY37, 1),
                (PythonTargetVersion::Py313, PythonVersion::PY313, 0),
            ] {
                let configured = super::factory::new(
                    Settings::new(target),
                    QuietKit,
                    node_fields(QuietKit),
                    crate::fixtures::contracts::nodes(),
                    annotations(QuietKit),
                );
                for kind in [PythonSourceKind::Python, PythonSourceKind::Stub] {
                    let selected = options_service::options(kind, target);
                    assert_eq!(selected.target_version(), expected);
                    let parsed =
                        ruff_python_parser::parse_unchecked("type Alias = int\n", selected);
                    assert_eq!(parsed.errors().len(), 0);
                    assert_eq!(parsed.unsupported_syntax_errors().len(), unsupported);
                    let (_, diagnostics) =
                        crate::outbound::syntax::fixtures::contract::observations(
                            &configured,
                            QuietKit,
                            kind,
                            "type Alias = int\n",
                        );
                    assert_eq!(diagnostics, unsupported);
                }
            }
            String::new()
        }
        Input::RecoveredModule => {
            let log = ParseLog::default();
            let measured = super::factory::new(
                Settings::default(),
                log.clone(),
                node_fields(log.clone()),
                crate::fixtures::contracts::nodes(),
                annotations(log.clone()),
            );
            let (parsed, _) = crate::outbound::syntax::fixtures::contract::observations(
                &measured,
                log.clone(),
                PythonSourceKind::Python,
                "def good():\n    pass\n",
            );
            assert!(parsed.iter().any(|(_, text)| text == "good"));
            assert_eq!(log.modules.load(Ordering::Relaxed), 1);
            let (recovered, _) = crate::outbound::syntax::fixtures::contract::observations(
                &measured,
                log.clone(),
                PythonSourceKind::Python,
                "x =\ndef kept():\n    pass\n",
            );
            assert!(recovered.iter().any(|(_, text)| text == "kept"));
            assert_eq!(log.modules.load(Ordering::Relaxed), 2);
            String::new()
        }
        Input::EmptyRoot => {
            let elements = crate::outbound::syntax::fixtures::contract::elements_of(&adapter, "");
            let first = elements
                .first()
                .map(|(kind, _)| <&str>::from(syntax_types::kind_name(*kind)));
            if first != Some("module") || elements.len() != 1_usize {
                return format!("unexpected empty elements: {elements:?}");
            }
            String::new()
        }
        Input::PinnedStandard => {
            let dump_path = standard.join("function.ast");
            let dump = match std::fs::read_to_string(&dump_path) {
                Ok(text) => text,
                Err(error) => return format!("missing {}: {error}", dump_path.display()),
            };
            let source_path = Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("tests/fixtures/relations/function/input.py");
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
        Input::WrongTreeIsADifference => {
            if diff_root("Assign", "Module(body=[])").is_some() {
                String::new()
            } else {
                "negative control failed to report difference".to_owned()
            }
        }
    }
}

#[test]
fn succeeds() {
    let adapter = default_parser();
    assert_eq!(adapter.settings(), Settings::default());
    crate::outbound::syntax::fixtures::contract::check(&adapter);
    check_reader_lifetime();
    assert_eq!(
        PythonVersion::latest(),
        PythonVersion::PY315,
        "PythonTargetVersion::Latest cache identity must match ruff's latest()"
    );
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}

/// A test projection that records the two kinds that distinguish these walks.
struct Projection {
    /// Projected file roots.
    modules: AtomicUsize,
    /// Attributes reached only by parsing the annotation.
    attributes: AtomicUsize,
}

impl NodeFieldsServicePort for Arc<Projection> {
    fn module_body<'t>(&self, _module: &'t ModModule, _out: &mut Vec<ChildField<'t>>) {
        let _previous = self.modules.fetch_add(1, Ordering::Relaxed);
    }

    fn child_fields<'t>(&self, placed: Placed<'t>, out: &mut Vec<ChildField<'t>>) {
        if let AnyNodeRef::ModModule(module) = placed.node {
            self.module_body(module, out);
        }
        if let AnyNodeRef::ExprAttribute(_) = placed.node {
            let _previous = self.attributes.fetch_add(1, Ordering::Relaxed);
        }
    }
}

/// Only the expanded annotation contains an attribute.
fn check_selected_projection() -> String {
    let fields = Arc::new(Projection {
        modules: AtomicUsize::new(0),
        attributes: AtomicUsize::new(0),
    });
    let parser = super::factory::new(
        Settings::default(),
        QuietKit,
        Arc::clone(&fields),
        crate::fixtures::contracts::nodes(),
        annotations(QuietKit),
    );
    let (_, diagnostics) = crate::outbound::syntax::fixtures::contract::observations(
        &parser,
        QuietKit,
        PythonSourceKind::Python,
        "value: 'pkg.Type'\n",
    );
    assert_eq!(diagnostics, 0);
    let modules = fields.modules.load(Ordering::Relaxed);
    let attributes = fields.attributes.load(Ordering::Relaxed);
    if (modules, attributes) == (1, 1) {
        String::new()
    } else {
        format!("expected one module and one embedded attribute, saw {modules} and {attributes}")
    }
}

/// Compose annotation selection with the same model and recorder as the production parser.
fn annotations(kit: impl Instruments) -> impl StringAnnotationsServicePort + Send + Sync + 'static {
    let nodes = crate::fixtures::contracts::nodes();
    let lookups = crate::fixtures::contracts::model_lookups(
        crate::fixtures::contracts::scopes(),
        kit.clone(),
    );
    crate::domain::string_annotations::factory::new(
        lookups.builder(),
        crate::fixtures::contracts::scopes(),
        crate::fixtures::contracts::lexical_facts(
            crate::fixtures::contracts::spelling(),
            nodes.clone(),
            &lookups,
        ),
        crate::domain::semantic_syntax::factory::new(
            crate::fixtures::contracts::names(kit.clone()),
            nodes,
            kit.clone(),
        ),
        kit,
    )
}

/// Bind the standard parser for the module and projection cases.
fn default_parser() -> impl SyntaxOutboundPort<QuietKit> {
    super::factory::new(
        Settings::default(),
        QuietKit,
        node_fields(QuietKit),
        crate::fixtures::contracts::nodes(),
        annotations(QuietKit),
    )
}

/// The native parse and the visitor share one measurement and one set of buffers.
fn check_reader_lifetime() {
    let log = ParseLog::default();
    let parser = super::factory::new(
        Settings::default(),
        log.clone(),
        node_fields(log.clone()),
        crate::fixtures::contracts::nodes(),
        annotations(log.clone()),
    );
    observe_reader(&parser, &log);
}

/// Inspect storage after the native module is released on success and early return.
fn observe_reader<S>(parser: &S, log: &ParseLog)
where
    S: SyntaxOutboundPort<ParseLog>,
{
    let mut tree = ryo_provider_fixtures::trees(log.clone()).empty();
    let mut scratch = PythonScratch::default();
    let input =
        crate::outbound::syntax::fixtures::contract::request("types.py", b"value: 'pkg.Type'\n");
    let kinds = Count::from(crate::domain::syntax::types::kinds().count());
    let sink = TreeRead::writer(&mut tree, kinds);
    let mut reader = S::Session::from((parser, &mut *sink, &mut scratch));
    reader.read(&input).expect("annotation");
    let module = reader.parsed().expect("published tree");
    assert_eq!(module.ast.segments.len(), 1);
    let capacity = (
        module.ast.parents.capacity(),
        module.ast.ends.capacity(),
        module.ast.segments.capacity(),
    );
    assert_eq!(log.visits.load(Ordering::Relaxed), 0);
    drop(reader);
    assert_eq!(log.visits.load(Ordering::Relaxed), 1);
    assert_eq!(
        (
            scratch.walk.parents.capacity(),
            scratch.walk.ends.capacity(),
            scratch.walk.segments.capacity()
        ),
        capacity
    );
    assert!(
        scratch.walk.parents.is_empty()
            && scratch.walk.ends.is_empty()
            && scratch.walk.segments.is_empty()
    );
    let next_sink = TreeRead::writer(&mut tree, kinds);
    let mut next_reader = S::Session::from((parser, &mut *next_sink, &mut scratch));
    next_reader.read(&input).expect("reused annotation");
    assert_eq!(next_reader.read(&input), Err(WalkError::Library));
    drop(next_reader);
    assert_eq!(log.visits.load(Ordering::Relaxed), 2);
}
