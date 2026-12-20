//! Telemetry contract for `ryo_python`: verifies strict LIFO `(seq, name)` span nesting,
//! empty open-span stack after both happy-path and error-path calls (parse errors, `Unsupported`,
//! malformed manifests, `ProjectContext` errors), and non-zero measurement counts including `consulted`.
use super::contract::QuietKit;
use super::tables_fake::ColumnSink;
use crate::support::contract::FixtureLanguage;
use crate::support::observe::Observe as _;
use crate::support::tables_fake::{self, CheckFile};
use ryo_language::BindingReadColumn;
use ryo_language::BindingShadowColumn;
use ryo_language::CatalogServicePort as _;
use ryo_language::CellWord;
use ryo_language::Column;
use ryo_language::ColumnNumber;
use ryo_language::Demand;
use ryo_language::FileId;
use ryo_language::Instruments;
use ryo_language::LookupScopeColumn;
use ryo_language::MeasurementCount;
use ryo_language::OutcomeName;
use ryo_language::PointName;
use ryo_language::ReferenceColumn;
use ryo_language::Relation;
use ryo_language::ResolvesColumn;
use ryo_language::ScopeColumn;
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::author::types::ByteSlice;
use ryo_language::author::types::FilePath;
use ryo_language::author::types::GivenProjectInventory;
use ryo_language::author::types::ObservedEntries;
use ryo_language::author::types::ProjectInventoryCompleteness;
use ryo_language::author::types::ProjectSearchScope;
use ryo_language::author::types::Repository;
use ryo_language::author::types::RootPath;
use ryo_language::author::types::SourcePath;
use ryo_language::connection::concepts::facts::interface::FileFactsServicePort;
use ryo_language::connection::concepts::manifest::types::ManifestFile;
use ryo_language::connection::concepts::manifest::types::ManifestText;
use ryo_language::connection::concepts::manifest::types::ProjectRequest;
use ryo_language::connection::concepts::project_rows::types::ProjectFileRows;
use ryo_language::connection::concepts::typed_reader::types::NumberedFile;
use ryo_language::connection::concepts::walk_engine::interface::NumberedReaderServicePort as NumberedReader;
use ryo_language::connection::concepts::walk_engine::interface::WalkEngineServicePort;
use ryo_language::connection::errors::ProjectError;
use ryo_language::connection::errors::WalkError;
use ryo_language::connection::types::FactAnswer;
use ryo_language::connection::types::FillExtent;
use ryo_language::connection::types::LanguageConnection;
use ryo_language::connection::types::LanguageNaming;
use ryo_language::connection::types::NoteRequest;
use ryo_language::connection::types::VisitRequest;
use ryo_language::connection::types::WalkRequest;
use ryo_language::connection::types::WordRequest;
use ryo_language::connection::types::{FieldRequest, FillDemand};
use ryo_language::project::concepts::linked::interface::LinkedServicePort;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

/// Expected point for the walk syntax stage.
const WALK_SYNTAX: &str = "python.walk.syntax";
/// Expected point for the walk finished stage.
const WALK_FINISHED: &str = "python.walk.finished";
/// Expected point for the walk model stage.
const WALK_MODEL: &str = "python.walk.model";
/// Expected point for the project manifest stage.
const PROJECT_MANIFEST: &str = "python.project.manifest";
/// Expected point for the project context stage.
const PROJECT_CONTEXT: &str = "python.project.context";

/// LIFO span token returned by `PointLog::enter`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct SpanToken {
    /// Monotonic sequence number for strict LIFO pairing checks.
    seq: u64,
    /// Point name entered.
    name: &'static str,
}

/// Recorded telemetry state shared between a kit and assertions.
#[derive(Debug, Default)]
struct Recorded {
    /// Next span sequence id.
    next_seq: u64,
    /// Currently open spans in LIFO order.
    open: Vec<SpanToken>,
    /// LIFO pairing violations detected during `leave`.
    violations: Vec<String>,
    /// Ordered enter events.
    entered: Vec<&'static str>,
    /// Ordered leave events.
    left: Vec<&'static str>,
    /// Parent point name observed at each enter (verifying nesting like `WalkSyntax ⊃ WalkFinished`).
    parents: Vec<(&'static str, Option<&'static str>)>,
    /// Accumulated measurement counts by counter name.
    counts: BTreeMap<&'static str, u64>,
}

/// Shared recording `Instruments` implementation verifying strict LIFO token pairing and counts.
#[derive(Clone, Debug, Default)]
struct PointLog {
    /// Shared log protected by a mutex.
    state: Arc<Mutex<Recorded>>,
}

impl PointLog {
    /// Checks parser ownership and conditional lexical recovery on the most recent walk.
    fn assert_parser_passes(&self, recovery: usize, semantic: usize, rounds: usize) {
        let guard = match self.state.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        let parent = Some(
            "ryo_python::outbound::syntax::adapters::ruff_python_parser::adapter::SyntaxRuffPythonParserAdapter.read",
        );
        let module_options = "ryo_python::outbound::syntax::adapters::ruff_python_parser::passes::options::RuffPasses.module_options";
        let configuration: Vec<_> = guard
            .parents
            .iter()
            .filter_map(|&(child, owner)| (child == module_options).then_some(owner))
            .collect();
        // Python always constructs the body fields, including the recovery walk.
        let modules: Vec<_> = guard
            .parents
            .iter()
            .filter_map(|&(child, owner)| {
                (child == "ryo_python::domain::node_fields::service::NodeFieldsService.module_body")
                    .then_some(owner)
            })
            .collect();
        assert_eq!(
            modules,
            [Some(
                "ryo_python::outbound::syntax::adapters::ruff_python_parser::passes::writer::RuffPasses.write_module"
            )],
            "only the module writer projects the body"
        );
        assert_eq!(
            configuration,
            [Some(
                "ryo_python::outbound::syntax::adapters::ruff_python_parser::passes::walk::RuffPasses.parse_module"
            )],
            "one native configuration per module parse"
        );
        for (point, calls) in [
            (
                "ryo_python::outbound::syntax::adapters::ruff_python_parser::passes::walk::RuffPasses.parse_module",
                1,
            ),
            (
                "ryo_python::outbound::syntax::adapters::ruff_python_parser::passes::writer::RuffPasses.write_module",
                1,
            ),
            (
                "ryo_python::outbound::syntax::adapters::ruff_python_parser::passes::lexical::RuffPasses.complete",
                recovery,
            ),
            (
                "ryo_python::outbound::syntax::adapters::ruff_python_parser::passes::future::RuffPasses.directives",
                semantic,
            ),
            (
                "ryo_python::outbound::syntax::adapters::ruff_python_parser::passes::scopes::RuffPasses.module_scope",
                semantic,
            ),
            (
                "ryo_python::outbound::syntax::adapters::ruff_python_parser::passes::declaration::RuffPasses.declarations",
                semantic,
            ),
            (
                "ryo_python::outbound::syntax::adapters::ruff_python_parser::passes::annotation::RuffPasses.annotations",
                semantic,
            ),
            (
                "ryo_python::outbound::syntax::adapters::ruff_python_parser::passes::embedded::RuffPasses.write_round",
                rounds,
            ),
        ] {
            let seen = guard
                .parents
                .iter()
                .filter(|&&(child, owner)| child == point && owner == parent)
                .count();
            assert_eq!(seen, calls, "parser adapter calls to {point}");
        }
    }

    /// Clears recorded history while asserting no unclosed spans or LIFO violations exist.
    fn assert_balanced_and_reset(&self, label: &str) {
        let mut guard = match self.state.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        assert!(
            guard.open.is_empty(),
            "{label}: unclosed telemetry spans remained open: {:?}",
            guard.open
        );
        assert!(
            guard.violations.is_empty(),
            "{label}: LIFO span pairing violations: {:?}",
            guard.violations
        );
        guard.entered.clear();
        guard.left.clear();
        guard.parents.clear();
        guard.counts.clear();
    }

    /// Total scopes with this exact production name.
    fn scope_count(&self, point: &str) -> usize {
        let guard = match self.state.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        guard.entered.iter().filter(|name| **name == point).count()
    }

    /// File passes in the order they first became necessary, including any rebuilds.
    fn semantic_passes(&self) -> Vec<&'static str> {
        let guard = match self.state.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        guard
            .entered
            .iter()
            .copied()
            .filter(|name| name.starts_with("ryo_python::domain::model_"))
            .collect()
    }

    /// Counts how many times `point` left.
    fn leaves(&self, point: &str) -> usize {
        let guard = match self.state.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        guard.left.iter().filter(|name| **name == point).count()
    }

    /// Returns whether `child` was entered directly inside `parent`.
    fn entered_inside(&self, child_name: &str, parent_name: &str) -> bool {
        let guard = match self.state.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        guard.parents.iter().any(|&(entry_child, entry_parent)| {
            entry_child == child_name && entry_parent == Some(parent_name)
        })
    }

    /// Returns total recorded count for `name`.
    fn total_count(&self, name: &str) -> u64 {
        let guard = match self.state.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        guard.counts.get(name).copied().unwrap_or(0_u64)
    }
}

impl Instruments for PointLog {
    type Start = SpanToken;
    fn measure_leaf<T>(&self, point: PointName, operation: impl FnOnce() -> T) -> T {
        self.measure(point, operation)
    }

    fn enter(&self, point: PointName) -> Self::Start {
        let name = <&str>::from(point);
        let mut guard = match self.state.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        guard.next_seq = guard.next_seq.saturating_add(1_u64);
        let token = SpanToken {
            seq: guard.next_seq,
            name,
        };
        let parent = guard.open.last().map(|top| top.name);
        guard.open.push(token);
        guard.entered.push(name);
        guard.parents.push((name, parent));
        token
    }

    fn leave(&self, start: Self::Start, counts: &[MeasurementCount]) {
        let mut guard = match self.state.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        match guard.open.pop() {
            Some(top) if top == start => {}
            other => {
                guard
                    .violations
                    .push(format!("expected LIFO top {start:?}, popped {other:?}"));
            }
        }
        guard.left.push(start.name);
        for item in counts {
            let key = <&str>::from(item.name);
            let entry = guard.counts.entry(key).or_insert(0_u64);
            *entry = entry.saturating_add(u64::from(item.value));
        }
    }

    fn outcome(&self, _point: PointName, _outcome: OutcomeName) {}
}

/// Checks no selected hosts, a shared batch, and a nested forward reference.
fn exercise_string_rounds(
    language: &LanguageConnection<impl WalkEngineServicePort, impl LinkedServicePort>,
    log: &PointLog,
) {
    const ATTRIBUTE: &str =
        "ryo_python::domain::expression_fields::service::ExpressionFieldWriter.attribute_fields";
    const MODULE: &str = "ryo_python::outbound::syntax::adapters::ruff_python_parser::passes::writer::RuffPasses.write_module";
    const EMBEDDED: &str = "ryo_python::outbound::syntax::adapters::ruff_python_parser::passes::embedded::RuffPasses.write_round";
    let mut reader = language.as_ref().walk.as_ref().open();

    let mut symbols = Symbols::default();
    let mixed = "x: 'os.PathLike' = os.name\n";
    for (source, rounds, count) in [
        (mixed, 1, 1),
        ("x = 'text'\n", 0_usize, 0_usize),
        ("x: 'T'\ny: 'U'\n", 1, 2),
        ("x: \"list['T']\"\n", 2, 2),
    ] {
        let request = VisitRequest {
            request: WalkRequest {
                path: SourcePath::from("strings.py"),
                file: FileId::from(0_u32),
                source: ByteSlice::from(source.as_bytes()),
                fields: FieldRequest::Wanted,
                fills: FillDemand::Unwanted,
            },
            naming: LanguageNaming::Detected,
            notes: NoteRequest::Unwanted,
            words: WordRequest::Unwanted,
        };
        let mut sink = ColumnSink::default();
        let walked = tables_fake::check_file(
            &mut reader,
            request,
            &mut symbols,
            ReaderProbe::Embedded(Embedded {
                sink: &mut sink,
                source,
            }),
        );
        assert!(walked.is_ok(), "walk {source}: {walked:?}");
        assert_eq!(
            sink.columns.first().map(Vec::len),
            Some(count),
            "embedded expressions for {source}"
        );
        if source == mixed {
            assert_eq!(
                log.scope_count(ATTRIBUTE),
                2,
                "expected one attribute per tree"
            );
            assert!(
                log.entered_inside(ATTRIBUTE, MODULE),
                "missing module attribute"
            );
            assert!(
                log.entered_inside(ATTRIBUTE, EMBEDDED),
                "missing annotation attribute"
            );
        } else {
            assert_eq!(
                log.scope_count(ATTRIBUTE),
                0,
                "unexpected attribute in {source}"
            );
        }
        log.assert_parser_passes(0, 1, rounds);
        log.assert_balanced_and_reset(source);
    }
}

/// Exercises `WalkSyntax`, `WalkFinished`, and `WalkModel` telemetry points on `language`.
fn exercise_walk_points(
    language: &LanguageConnection<impl WalkEngineServicePort, impl LinkedServicePort>,
    log: &PointLog,
) {
    let mut reader = language.as_ref().walk.as_ref().open();

    let mut symbols = Symbols::default();
    let source =
        b"from __future__ import annotations\n\ndef f(x: 'int') -> 'str':\n    return str(x)\n";
    let request = VisitRequest {
        request: WalkRequest {
            path: SourcePath::from("pkg/mod.py"),
            file: FileId::from(0_u32),
            source: ByteSlice::from(&source[..]),
            fields: FieldRequest::Wanted,
            fills: FillDemand::Unwanted,
        },
        naming: LanguageNaming::Detected,
        notes: NoteRequest::Wanted,
        words: WordRequest::Unwanted,
    };
    let walked = tables_fake::check_file(&mut reader, request, &mut symbols, Exists);
    assert!(walked.is_ok(), "walk should succeed: {walked:?}");
    assert!(
        log.entered_inside(
            "ryo_python::outbound::syntax::adapters::ruff_python_parser::adapter::SyntaxRuffPythonParserAdapter.read",
            WALK_SYNTAX
        ) && log.entered_inside(
            WALK_FINISHED,
            "ryo_python::outbound::syntax::adapters::ruff_python_parser::adapter::SyntaxRuffPythonParserAdapter.read"
        ),
        "WalkFinished must nest strictly inside WalkSyntax"
    );
    assert!(
        log.scope_count(WALK_MODEL) >= 1_usize,
        "WalkModel must enter when string annotations are evaluated"
    );
    assert!(
        log.total_count("elements") >= 1_u64,
        "expected elements count >= 1"
    );
    assert!(
        log.total_count("strings") >= 1_u64,
        "expected strings count >= 1"
    );
    log.assert_parser_passes(0, 1, 1);
    log.assert_balanced_and_reset("happy walk");
    exercise_walk_error_points(&mut reader, &mut symbols, log);
}

/// Exercises error-path span balancing for parse-error and unsupported walk requests.
fn exercise_walk_error_points(
    reader: &mut impl NumberedReader,

    symbols: &mut Symbols,
    log: &PointLog,
) {
    // Error path 1: parse-error Python source still pairs WalkSyntax and WalkFinished in LIFO order.
    let broken_req = VisitRequest {
        request: WalkRequest {
            path: SourcePath::from("pkg/broken.py"),
            file: FileId::from(1_u32),
            source: ByteSlice::from(&b"def broken(:\n    pass\n"[..]),
            fields: FieldRequest::Unwanted,
            fills: FillDemand::Unwanted,
        },
        naming: LanguageNaming::Detected,
        notes: NoteRequest::Unwanted,
        words: WordRequest::Unwanted,
    };
    let broken_walked = reader.visit(broken_req, symbols, &mut |_file, _syms| {});
    assert!(
        broken_walked.is_ok(),
        "parse-error walk should complete with diagnostics: {broken_walked:?}"
    );
    assert_eq!(
        log.scope_count(WALK_SYNTAX),
        1_usize,
        "parse-error walk should enter WalkSyntax once"
    );
    assert_eq!(
        log.leaves(WALK_SYNTAX),
        1_usize,
        "parse-error walk should leave WalkSyntax once"
    );
    assert_eq!(
        log.scope_count(WALK_FINISHED),
        1_usize,
        "parse-error walk should enter WalkFinished once"
    );
    assert_eq!(
        log.leaves(WALK_FINISHED),
        1_usize,
        "parse-error walk should leave WalkFinished once"
    );
    log.assert_parser_passes(1, 0, 0);
    log.assert_balanced_and_reset("parse-error walk");

    // Error path 2: Unsupported file returns Err(WalkError::Unsupported) before entering any span.
    let unsupported_req = VisitRequest {
        request: WalkRequest {
            path: SourcePath::from("README.md"),
            file: FileId::from(2_u32),
            source: ByteSlice::from(&b"# readme\n"[..]),
            fields: FieldRequest::Unwanted,
            fills: FillDemand::Unwanted,
        },
        naming: LanguageNaming::Detected,
        notes: NoteRequest::Unwanted,
        words: WordRequest::Unwanted,
    };
    let unsupported = reader.visit(unsupported_req, symbols, &mut |_, _| {});
    assert_eq!(
        unsupported,
        Err(WalkError::Unsupported),
        "non-Python file must return WalkError::Unsupported"
    );
    assert_eq!(
        log.scope_count(WALK_SYNTAX),
        0_usize,
        "Unsupported must return before entering WalkSyntax"
    );
    log.assert_balanced_and_reset("unsupported walk");
}

/// Exercises `ProjectManifest` and `ProjectContext` across happy and error paths.
fn exercise_project_points(
    language: &LanguageConnection<impl WalkEngineServicePort, impl LinkedServicePort>,
    log: &PointLog,
) {
    // Happy path: valid manifest + complete Given inventory recording consulted markers.
    let root = RootPath::from(".".to_owned());
    let files = [
        FilePath::from("pkg/__init__.py".to_owned()),
        FilePath::from("pkg/mod.py".to_owned()),
        FilePath::from("pyproject.toml".to_owned()),
    ];
    let manifests = [ManifestFile {
        path: FilePath::from("pyproject.toml".to_owned()),
        text: ManifestText::from(
            "[project]\nname = \"demo\"\nversion = \"0.1.0\"\ndependencies = [\"requests>=2\"]\n"
                .to_owned(),
        ),
    }];
    let notes = [ByteSlice::from(&b""[..]); 3_usize];
    let wanted = [
        Relation::SourceDependency,
        Relation::PackageDependency,
        Relation::WorkspaceMember,
        Relation::FilePackage,
        Relation::ModuleIdentity,
        Relation::ProjectNamespaceMembership,
        Relation::ManifestDiagnostic,
    ];
    let observed_entries = ObservedEntries::default();
    let given_inventory = GivenProjectInventory {
        entries: Vec::new(),
        completeness: ProjectInventoryCompleteness::CompleteWithinDeclaredScope,
    };
    let search_scope = ProjectSearchScope::default();
    let project_request = ProjectRequest {
        root: &root,
        repository: Repository::Given,
        files: &files,
        manifests: &manifests,
        notes: &notes,
        wanted: &wanted,
        observed_entries: &observed_entries,
        given_inventory: &given_inventory,
        search_scope: &search_scope,
    };
    let mut project_symbols = Symbols::default();
    let mut out = ProjectFileRows::default();
    let resolved = language.as_ref().project.as_ref().project(
        &project_request,
        &mut project_symbols,
        &mut out,
    );
    assert!(
        resolved.is_ok(),
        "project resolve should succeed: {resolved:?}"
    );
    assert_eq!(
        log.scope_count(PROJECT_MANIFEST),
        1_usize,
        "happy project should enter ProjectManifest once"
    );
    assert_eq!(
        log.leaves(PROJECT_MANIFEST),
        1_usize,
        "happy project should leave ProjectManifest once"
    );
    assert_eq!(
        log.scope_count(PROJECT_CONTEXT),
        1_usize,
        "happy project should enter ProjectContext once"
    );
    assert_eq!(
        log.leaves(PROJECT_CONTEXT),
        1_usize,
        "happy project should leave ProjectContext once"
    );
    assert_eq!(
        log.total_count("manifests"),
        3,
        "the pep621, uv and Poetry readers each inspect pyproject.toml once"
    );
    assert!(
        log.total_count("consulted") >= 1_u64,
        "expected consulted count >= 1 for Given markers"
    );
    assert_eq!(
        log.scope_count(
            "ryo_python::domain::project_namespace::service::ProjectNamespaceService.memberships"
        ),
        1,
        "unexpected namespace resolutions for happy project"
    );
    assert_eq!(
        log.scope_count("ryo_python::domain::module_context::service::InventoryResolver.given"),
        2,
        "each source has one inventory search, independent of ancestor count"
    );
    assert_link_demand(log, 1, "happy project");
    assert_package_reads(log, 1);
    log.assert_balanced_and_reset("happy project");
    exercise_project_error_points(language, log);
}

/// Exercises error-path span balancing for malformed manifests and invalid disk-root context.
fn exercise_project_error_points(
    language: &LanguageConnection<impl WalkEngineServicePort, impl LinkedServicePort>,
    log: &PointLog,
) {
    // Error path 3: bad manifest still balances ProjectManifest cleanly.
    let bad_root = RootPath::from(".".to_owned());
    let bad_files = [FilePath::from("pyproject.toml".to_owned())];
    let bad_manifests = [ManifestFile {
        path: FilePath::from("pyproject.toml".to_owned()),
        text: ManifestText::from("[project\nbroken toml".to_owned()),
    }];
    let empty_note = [ByteSlice::from(&b""[..])];
    let bad_wanted = [Relation::PackageDependency, Relation::ManifestDiagnostic];
    let empty_observed = ObservedEntries::default();
    let default_inventory = GivenProjectInventory::default();
    let default_scope = ProjectSearchScope::default();
    let bad_manifest_req = ProjectRequest {
        root: &bad_root,
        repository: Repository::Given,
        files: &bad_files,
        manifests: &bad_manifests,
        notes: &empty_note,
        wanted: &bad_wanted,
        observed_entries: &empty_observed,
        given_inventory: &default_inventory,
        search_scope: &default_scope,
    };
    let mut bad_syms = Symbols::default();
    let mut bad_out = ProjectFileRows::default();
    let project = language.as_ref().project.as_ref();
    let bad_res = project.project(&bad_manifest_req, &mut bad_syms, &mut bad_out);
    assert!(
        bad_res.is_ok(),
        "malformed manifest should record refusal without failing project(): {bad_res:?}"
    );
    assert_eq!(
        log.scope_count(PROJECT_MANIFEST),
        1_usize,
        "bad manifest should enter ProjectManifest once"
    );
    assert_eq!(
        log.leaves(PROJECT_MANIFEST),
        1_usize,
        "bad manifest should leave ProjectManifest once"
    );
    assert_eq!(
        log.scope_count(
            "ryo_python::domain::project_namespace::service::ProjectNamespaceService.memberships"
        ),
        0,
        "unexpected namespace resolutions for bad manifest"
    );
    assert_eq!(
        log.total_count("manifests"),
        3,
        "a malformed manifest must still reach all three project readers"
    );
    assert_link_demand(log, 0, "bad manifest");
    assert_package_reads(log, 0);
    log.assert_balanced_and_reset("bad manifest");

    // Error path 4: ProjectContext error (NUL byte in disk root) balances ProjectContext before returning Err.
    let bad_ctx_root = RootPath::from("invalid\0disk-root".to_owned());
    let bad_ctx_files = [FilePath::from("pkg/mod.py".to_owned())];
    let bad_ctx_wanted = [Relation::ModuleIdentity];
    let bad_ctx_req = ProjectRequest {
        root: &bad_ctx_root,
        repository: Repository::Disk,
        files: &bad_ctx_files,
        manifests: &[],
        notes: &empty_note,
        wanted: &bad_ctx_wanted,
        observed_entries: &empty_observed,
        given_inventory: &default_inventory,
        search_scope: &default_scope,
    };
    let mut ctx_syms = Symbols::default();
    let mut ctx_out = ProjectFileRows::default();
    let ctx_err = project.project(&bad_ctx_req, &mut ctx_syms, &mut ctx_out);
    assert!(
        matches!(ctx_err, Err(ProjectError::Context { .. })),
        "invalid disk root must return ProjectError::Context: {ctx_err:?}"
    );
    assert_eq!(
        log.scope_count(PROJECT_CONTEXT),
        1_usize,
        "project context error should enter ProjectContext once"
    );
    assert_eq!(
        log.leaves(PROJECT_CONTEXT),
        1_usize,
        "project context error should leave ProjectContext once"
    );
    assert_eq!(
        log.scope_count(PROJECT_MANIFEST),
        0,
        "module identity alone must skip manifest reading"
    );
    log.assert_balanced_and_reset("project context error");
}

/// Link-time vocabulary spans must share the registered walk's recorder.
fn check_linked_vocabulary(log: &PointLog) {
    assert_eq!(
        log.scope_count(
            "ryo_language::walk::concepts::registrar::service::RegistrarService.symbol_table"
        ),
        2,
        "both manifest and walk registration must use the selected symbol policy"
    );
    assert_eq!(
        log.scope_count("language.vocabulary"),
        1,
        "exactly one vocabulary during linking"
    );
    for nested in [
        "ryo_python::domain::syntax::service::kind_names",
        "ryo_python::domain::labels::service::OrderedFields.names",
    ] {
        assert_eq!(log.scope_count(nested), 1, "{nested}");
        assert!(
            log.entered_inside(nested, "language.vocabulary"),
            "{nested}"
        );
    }
    log.assert_balanced_and_reset("linked walk vocabulary");
}

/// Verifies every Python point enters and leaves in strict LIFO order across happy and error paths.
pub(crate) fn run() {
    let log = PointLog::default();
    let language = FixtureLanguage::linked(log.clone());
    assert!(
        language.is_ok(),
        "python language should link cleanly: {:?}",
        language.err()
    );
    let Ok(language) = language else {
        return;
    };

    check_linked_vocabulary(&log);
    exercise_walk_points(&language, &log);
    exercise_string_rounds(&language, &log);
    exercise_semantic_passes(&language, &log);
    exercise_writers(&language, &log);
    exercise_expression_passes(&language, &log, "1\n", 0);
    exercise_expression_passes(&language, &log, "1.5\n", 1);
    exercise_keyed_writers(&language, &log);
    exercise_file_writers(&language, &log);
    exercise_string_readers(&language, &log);
    // 156 builtins plus 17 attribute, module and platform entries, independent of spelling or shadowing.
    exercise_batches(
        &language,
        &log,
        [(
            Relation::ImplicitSymbol,
            "ryo_python::domain::qualification::service::BuiltinWriter.builtin_rows",
        )],
        [("breakpoint = 0\n", [173]), ("pass\n", [173])],
    );
    exercise_batches(
        &language,
        &log,
        [(
            Relation::QualifiedName,
            "ryo_python::domain::model_names::service::NameBatch.fixed_words",
        )],
        [
            (
                include_str!("../fixtures/relations/qualified_name/input.py"),
                [2],
            ),
            ("pass\n", [0]),
        ],
    );
    exercise_batches(
        &language,
        &log,
        [(
            Relation::LookupScope,
            "ryo_python::domain::lookup_path::service::PathWriter.paths",
        )],
        [
            (
                include_str!("../fixtures/relations/lookup_scope/input.py"),
                [2],
            ),
            ("pass\n", [0]),
        ],
    );
    exercise_batches(
        &language,
        &log,
        [(
            Relation::TokenLink,
            "ryo_python::domain::token_links::service::TokenScanner.scan",
        )],
        [
            (
                include_str!("../fixtures/relations/token_link/input.py"),
                [16],
            ),
            ("", [0]),
        ],
    );
    let rows = super::conformance::read_indent_region_fixture(
        &language,
        "indent_region/input.py",
        include_bytes!("../fixtures/relations/indent_region/input.py"),
    );
    assert_eq!(
        rows,
        Ok(super::relations::indent_region_expected().rows),
        "named indentation rows"
    );
    assert!(
        log.entered_inside(
            "ryo_python::domain::layout_facts::service::LayoutFactsService.indent_regions",
            "ryo_python::domain::indent_region::service::IndentRegionService.fill"
        ),
        "the named fill must use its injected indentation scanner"
    );
    log.assert_balanced_and_reset("named indentation");
    exercise_project_points(&language, &log);
}

/// A syntax-only read builds no model. Resolution shares the lexical pass with flow, and
/// repeating any of the requests must return the same columns without rebuilding anything.
fn exercise_semantic_passes(
    language: &LanguageConnection<impl WalkEngineServicePort, impl LinkedServicePort>,
    log: &PointLog,
) {
    check_semantic_passes(language, log, "x = 1\nx\n", 1, 1, 1, 1);
    // The nonlocal target skips middle. Rebuild definitions with its corrected owner.
    check_semantic_passes(
        language,
        log,
        "def outer():\n    x = 1\n    def middle():\n        def inner():\n            nonlocal x\n            x += 1\n            return x\n        return inner\n    return middle\n",
        2,
        // Three functions and two assignments bind names on each pass.
        5,
        // Each of the three return statements reads one name.
        3,
        // Flow also reads the augmented target and records the nonlocal declaration.
        5,
    );
}

/// Exercise each demand twice on exactly the same file and verify the ordered prefix of work.
fn check_semantic_passes(
    language: &LanguageConnection<impl WalkEngineServicePort, impl LinkedServicePort>,
    log: &PointLog,
    source: &str,
    definition_passes: usize,
    bindings: usize,
    reads: usize,
    flow_lookups: usize,
) {
    const BINDING_SCOPE: &str =
        "ryo_python::domain::model_declarations::service::ModelDeclarationsService.binding_scope";
    let mut lexical = vec![
        "ryo_python::domain::model_view::service::ModelBuilder.prepare_lexical",
        "ryo_python::domain::model_lexical::service::LexicalBuilder.build",
        "ryo_python::domain::model_declarations::service::DeclarationsBuilder.build",
    ];
    for pass in 0..definition_passes {
        lexical.push("ryo_python::domain::model_definitions::service::DefinitionsBuilder.build");
        lexical.extend(std::iter::repeat_n(BINDING_SCOPE, bindings));
        if pass == 0 {
            lexical.push(
                "ryo_python::domain::model_definitions::service::ModelDefinitionsService.routed",
            );
        }
    }
    let mut resolution =
        vec!["ryo_python::domain::model_resolution::service::ResolutionBuilder.build"];
    resolution.extend(std::iter::repeat_n(
        "ryo_python::domain::model_resolution::service::ModelResolutionService.resolve",
        reads,
    ));
    let mut flow = vec![
        "ryo_python::domain::model_schedule::service::ModelScheduleService.build",
        "ryo_python::domain::model_flow::service::FlowBuilder.build",
        "ryo_python::domain::model_reaching::service::MutationBuilder.list_mutations",
        "ryo_python::domain::model_frames::service::FrameInterpreter.interpret",
    ];
    flow.extend(std::iter::repeat_n(BINDING_SCOPE, flow_lookups));
    let mut reader = language.as_ref().walk.as_ref().open();

    let mut symbols = Symbols::default();
    let request = VisitRequest {
        request: WalkRequest {
            path: SourcePath::from("model.py"),
            file: FileId::from(0_u32),
            source: ByteSlice::from(source.as_bytes()),
            fields: FieldRequest::Wanted,
            fills: FillDemand::Unwanted,
        },
        naming: LanguageNaming::Detected,
        notes: NoteRequest::Unwanted,
        words: WordRequest::Unwanted,
    };
    let mut visits = 0_usize;
    let walked = tables_fake::check_file(
        &mut reader,
        request,
        &mut symbols,
        ReaderProbe::SemanticStages(SemanticStages {
            visits: &mut visits,
            log,
            lexical,
            resolution,
            flow,
        }),
    );
    assert_eq!(walked, Ok(()), "semantic walk");
    assert_eq!(visits, 1, "one visited file");
    for writer in [
        "ryo_python::domain::lexical_facts::service::LexicalWriter.defines_rows",
        "ryo_python::domain::lexical_facts::service::LexicalWriter.resolves_rows",
        "ryo_python::domain::binding_facts::service::BindingWriter.binding_read_rows",
    ] {
        assert_eq!(
            log.scope_count(writer),
            2,
            "each demand rewrites its output via {writer}"
        );
    }
    log.assert_balanced_and_reset("lazy semantic passes");
}

/// Both kinds of functions share a single batch. Unannotated files skip evaluation entirely.
fn exercise_writers(
    language: &LanguageConnection<impl WalkEngineServicePort, impl LinkedServicePort>,
    log: &PointLog,
) {
    let mut reader = language.as_ref().walk.as_ref().open();

    let mut symbols = Symbols::default();
    for (source, evaluations) in [
        ("def f(): pass\nasync def g(): return 1\n", 0_usize),
        (
            "def f(x: int): pass\nasync def g() -> int: return 1\n",
            1_usize,
        ),
    ] {
        let request = VisitRequest {
            request: WalkRequest {
                path: SourcePath::from("writers.py"),
                file: FileId::from(0_u32),
                source: ByteSlice::from(source.as_bytes()),
                fields: FieldRequest::Wanted,
                fills: FillDemand::Unwanted,
            },
            naming: LanguageNaming::Detected,
            notes: NoteRequest::Unwanted,
            words: WordRequest::Unwanted,
        };
        let mut terminals = ColumnSink::default();
        let mut annotations = ColumnSink::default();
        let walked = tables_fake::check_file(
            &mut reader,
            request,
            &mut symbols,
            ReaderProbe::RowWriters(RowWriters {
                terminals: &mut terminals,
                annotations: &mut annotations,
            }),
        );
        assert_eq!(walked, Ok(()), "writer walk for {source}");
        assert_eq!(
            terminals.columns.first().map(Vec::len),
            Some(2),
            "synchronous and asynchronous functions"
        );
        assert_eq!(
            annotations
                .columns
                .first()
                .is_some_and(|column| !column.is_empty()),
            evaluations > 0,
            "annotation rows for {source}"
        );
        let rows =
            "ryo_python::domain::annotation_evaluation::service::AnnotationEvaluationService.rows";
        assert_eq!(
            log.scope_count(rows),
            evaluations,
            "annotation batches for {source}"
        );
        assert_eq!(
            log.entered_inside(rows, "ryo_python::domain::relations::collections::relations::annotation_evaluation::item::AnnotationEvaluationItem.fill"),
            evaluations > 0,
            "annotation traversal belongs to the worker's relation reader"
        );
        assert_eq!(
            log.scope_count(
                "ryo_python::domain::terminal_facts::service::TerminalFactsService.rows"
            ),
            1,
            "terminal batches for {source}"
        );
        log.assert_balanced_and_reset(source);
    }
}

/// Each expression index is independent. Reading the same node by key after the whole
/// relation must reuse the index and produce the same single row on this file.
fn exercise_expression_passes(
    language: &LanguageConnection<impl WalkEngineServicePort, impl LinkedServicePort>,
    log: &PointLog,
    source: &str,
    normalizations: usize,
) {
    let mut reader = language.as_ref().walk.as_ref().open();

    let mut symbols = Symbols::default();
    let request = VisitRequest {
        request: WalkRequest {
            path: SourcePath::from("literal.py"),
            file: FileId::from(0_u32),
            source: ByteSlice::from(source.as_bytes()),
            fields: FieldRequest::Wanted,
            fills: FillDemand::Unwanted,
        },
        naming: LanguageNaming::Detected,
        notes: NoteRequest::Unwanted,
        words: WordRequest::Unwanted,
    };
    let mut visits = 0_usize;
    let walked = tables_fake::check_file(
        &mut reader,
        request,
        &mut symbols,
        ReaderProbe::ExpressionStages(ExpressionStages {
            visits: &mut visits,
            log,
        }),
    );
    assert_eq!(walked, Ok(()), "expression walk");
    assert_eq!(visits, 1, "one expression file");
    let keys = "ryo_python::domain::key_facts::service::KeyFactsService.keyed";
    let numbers = "ryo_python::domain::constant_numbers::service::ConstantNumbersService.float_key";
    assert!(log.entered_inside(keys, "ryo_python::domain::relations::collections::relations::constant_key::item::ConstantKeyItem.fill"), "the key pass belongs to the worker's constant reader");
    assert_eq!(
        log.scope_count(numbers),
        normalizations,
        "shared numeric pass for {source}"
    );
    assert_eq!(
        log.entered_inside(numbers, keys),
        normalizations > 0,
        "numeric normalization belongs to the key pass"
    );
    log.assert_balanced_and_reset("expression facts");
}

/// Exercise one populated selection, a repeat, and a miss for each semantic key.
fn exercise_keyed_writers(
    language: &LanguageConnection<impl WalkEngineServicePort, impl LinkedServicePort>,
    log: &PointLog,
) {
    let request = VisitRequest {
        request: WalkRequest {
            path: SourcePath::from("keys.py"),
            file: FileId::from(0_u32),
            source: ByteSlice::from(b"x = 1\nx = 2\ny = [a for a in b]\nz = x + x\n".as_slice()),
            fields: FieldRequest::Wanted,
            fills: FillDemand::Unwanted,
        },
        naming: LanguageNaming::Detected,
        notes: NoteRequest::Unwanted,
        words: WordRequest::Unwanted,
    };
    let mut visits = 0_usize;
    let walked = tables_fake::check_file(
        &mut language.as_ref().walk.as_ref().open(),
        request,
        &mut Symbols::default(),
        ReaderProbe::KeyWriters(KeyWriters {
            visits: &mut visits,
            log,
        }),
    );
    assert_eq!(walked, Ok(()), "keyed walk");
    assert_eq!(visits, 1, "one keyed file");
    log.assert_balanced_and_reset("keyed rows");
}

/// Catalog keys and production points for the Python semantic writers.
fn keyed_writers() -> [(Relation, Column, &'static str); 6] {
    [
        (
            Relation::BindingRead,
            Column::BindingRead(BindingReadColumn::Name),
            "ryo_python::domain::keyed_rows::service::KeyedRowsService.binding_read_rows_of",
        ),
        (
            Relation::BindingShadow,
            Column::BindingShadow(BindingShadowColumn::Binding),
            "ryo_python::domain::keyed_rows::service::KeyedRowsService.binding_shadow_rows_of",
        ),
        (
            Relation::LookupScope,
            Column::LookupScope(LookupScopeColumn::Reference),
            "ryo_python::domain::keyed_rows::service::KeyedRowsService.lookup_scope_rows_of",
        ),
        (
            Relation::Reference,
            Column::Reference(ReferenceColumn::Occurrence),
            "ryo_python::domain::keyed_rows::service::KeyedRowsService.reference_rows_of",
        ),
        (
            Relation::Resolves,
            Column::Resolves(ResolvesColumn::Occurrence),
            "ryo_python::domain::keyed_rows::service::KeyedRowsService.resolves_rows_of",
        ),
        (
            Relation::Scope,
            Column::Scope(ScopeColumn::Child),
            "ryo_python::domain::keyed_rows::service::KeyedRowsService.scope_rows_of",
        ),
    ]
}

/// One writer per demand, including files without matching syntax.
fn exercise_file_writers(
    language: &LanguageConnection<impl WalkEngineServicePort, impl LinkedServicePort>,
    log: &PointLog,
) {
    let writers = [
        (
            Relation::BytesLiteral,
            "ryo_python::domain::literal_facts::service::LiteralWriter.bytes_literal_rows",
        ),
        (
            Relation::StringLiteral,
            "ryo_python::domain::literal_facts::service::LiteralWriter.string_literal_rows",
        ),
        (
            Relation::InterpolatedStringLiteral,
            "ryo_python::domain::literal_facts::service::LiteralWriter.interpolated_string_literal_rows",
        ),
        (
            Relation::LiteralProperties,
            "ryo_python::domain::literal_facts::service::LiteralWriter.literal_properties_rows",
        ),
    ];
    exercise_batches(
        language,
        log,
        writers,
        [
            (
                "first = b'a'\nsecond = b'b'\ntext = 's'\nmessage = f'pre{first}post'\n",
                [2, 2, 2, 3],
            ),
            ("pass\n", [0, 0, 0, 0]),
        ],
    );
    exercise_batches(
        language,
        log,
        [(
            Relation::Identifier,
            "ryo_python::domain::node::service::IdentifierWriter.identifier_rows",
        )],
        [("foo = bar + baz\n", [3]), ("pass\n", [0])],
    );
    exercise_row_clocks(
        language,
        log,
        [(
            Relation::NumericLiteral,
            "ryo_python::domain::numeric_literals::service::NumericLiteralWriter.numeric_literal_rows",
        )],
        [("0x10, 2.0, 1j, True\n", [2], [3]), ("pass\n", [0], [1])],
    );
    exercise_batches(
        language,
        log,
        [
            (
                Relation::ExpressionShape,
                "ryo_python::domain::expression_shapes::service::ExpressionShapeWriter.expression_shape_rows",
            ),
            (
                Relation::ExpressionType,
                "ryo_python::domain::expression_types::service::ExpressionTypeWriter.expression_type_rows",
            ),
        ],
        [("1\n2\n", [2, 2]), ("pass\n", [0, 0])],
    );
    for point in [
        "ryo_python::domain::spec_facts::service::SpecFactsService.owned_fields",
        "ryo_python::domain::standard_format_spec::service::FStringWriter.fstring_rows",
    ] {
        exercise_batches(
            language,
            log,
            [(Relation::FormatSpecification, point)],
            [("f'{x:08d} {y:q}'\n", [2]), ("pass\n", [0])],
        );
    }
    exercise_binary64_writer(language, log);
    let names = [
        (
            Relation::CallArgument,
            "ryo_python::domain::name_facts::service::CallArgumentWriter.call_argument_rows",
        ),
        (
            Relation::StandardLibraryImport,
            "ryo_python::domain::standard_library::service::StandardImportWriter.standard_library_import_rows",
        ),
    ];
    exercise_batches(
        language,
        log,
        names,
        [
            (
                "import os.path, sys, not_in_stdlib\nf(value, arg=2)\n",
                [2, 2],
            ),
            ("pass\n", [0, 0]),
        ],
    );
}

/// Repeated demands return identical rows and use one writer span per call.
fn exercise_batches<const N: usize>(
    language: &LanguageConnection<impl WalkEngineServicePort, impl LinkedServicePort>,
    log: &PointLog,
    writers: [(Relation, &'static str); N],
    cases: [(&str, [usize; N]); 2],
) {
    exercise_row_clocks(
        language,
        log,
        writers,
        cases.map(|(source, counts)| (source, counts, [1; N])),
    );
}

/// Compare independently expected row counts and measurement counts on two demands.
fn exercise_row_clocks<const N: usize>(
    language: &LanguageConnection<impl WalkEngineServicePort, impl LinkedServicePort>,
    log: &PointLog,
    writers: [(Relation, &'static str); N],
    cases: [(&str, [usize; N], [usize; N]); 2],
) {
    let mut reader = language.as_ref().walk.as_ref().open();

    let mut symbols = Symbols::default();
    for (source, expected, clocks) in cases {
        let request = VisitRequest {
            request: WalkRequest {
                path: SourcePath::from("writers.py"),
                file: FileId::from(0_u32),
                source: ByteSlice::from(source.as_bytes()),
                fields: FieldRequest::Wanted,
                fills: FillDemand::Unwanted,
            },
            naming: LanguageNaming::Detected,
            notes: NoteRequest::Unwanted,
            words: WordRequest::Unwanted,
        };
        let mut visits = 0_usize;
        let walked = tables_fake::check_file(
            &mut reader,
            request,
            &mut symbols,
            WriterClocks {
                source,
                visits: &mut visits,
                log,
                writers,
                expected,
                clocks,
            },
        );
        assert_eq!(walked, Ok(()), "batch walk for {source}");
        assert_eq!(visits, 1, "one file for {source}");
        log.assert_balanced_and_reset("row writers");
    }
}

/// One demand decision per resolution and link analysis only on a requested path.
fn assert_link_demand(log: &PointLog, expected: usize, scenario: &str) {
    assert_eq!(
        log.scope_count("ryo_python::domain::manifests::service::ManifestsService.links_demand"),
        1,
        "check project link demand once for {scenario}"
    );
    assert_eq!(
        log.scope_count("ryo_python::domain::links::service::LinkResolver.linked"),
        expected,
        "resolve only requested links for {scenario}"
    );
}

/// The percent grammar emits summaries even for malformed inputs, fields only for successful ones.
fn exercise_percent_writers(
    language: &LanguageConnection<impl WalkEngineServicePort, impl LinkedServicePort>,
    log: &PointLog,
) {
    exercise_batches(
        language,
        log,
        [
            (
                Relation::FormatParse,
                "ryo_python::domain::format_syntax::service::PercentWriter.parse_rows",
            ),
            (
                Relation::FormatField,
                "ryo_python::domain::format_syntax::service::PercentWriter.field_rows",
            ),
        ],
        [("'%s %d'\n'%n'\n'100%%'\n", [3, 2]), ("pass\n", [0, 0])],
    );
}

/// Only the full project requests workspace membership and file ownership.
fn assert_package_reads(log: &PointLog, additional: usize) {
    assert_eq!(
        log.scope_count("ryo_python::domain::patterns::service::WorkspaceMatcher.members_of"),
        1 + additional,
        "one membership pass for each dependency and workspace request"
    );

    assert_eq!(
        log.scope_count("ryo_python::domain::dependencies::service::DependencyReader.wirings_in"),
        1,
        "read dependencies once including refused manifests"
    );
    assert_eq!(
        log.scope_count("ryo_python::domain::packages::service::PackageReader.holdings_in"),
        additional,
        "read only requested package relations"
    );
    assert_eq!(
        log.scope_count("ryo_python::domain::packages::service::PackageReader.placed_in"),
        additional,
        "read only requested package relations"
    );
}

/// Reuse the buffers over several literals and a malformed middle segment.
fn exercise_raw_fields(
    language: &LanguageConnection<impl WalkEngineServicePort, impl LinkedServicePort>,
    log: &PointLog,
) {
    exercise_batches(
        language,
        log,
        [(
            Relation::RawFormatField,
            "ryo_python::domain::raw_format::service::RawFieldWriter.field_rows",
        )],
        [("'%s' '%n' '%d'\n'%s'\n", [3]), ("pass\n", [0])],
    );
}

/// Exercise the independent grammar and embedded expression passes.
fn exercise_string_readers(
    language: &LanguageConnection<impl WalkEngineServicePort, impl LinkedServicePort>,
    log: &PointLog,
) {
    exercise_percent_writers(language, log);
    exercise_raw_fields(language, log);
    exercise_batches(
        language,
        log,
        [(
            Relation::LiteralExpressionParse,
            "ryo_python::domain::literal_expression_parsing::service::LiteralParseWriter.parse_rows",
        )],
        [("'T'\n'unclosed('\n", [2]), ("pass\n", [0])],
    );
    exercise_batches(
        language,
        log,
        [(
            Relation::EmbeddedExpression,
            "ryo_python::domain::semantic_syntax::service::EmbeddedExpressionWriter.embedded_rows",
        )],
        [("x: 'T'\ny: 'U'\n", [2]), ("x = 'plain'\n", [0])],
    );
}

/// Each requested numeric batch contains exactly one float. Other literals never invoke the formatter.
fn exercise_binary64_writer(
    language: &LanguageConnection<impl WalkEngineServicePort, impl LinkedServicePort>,
    log: &PointLog,
) {
    exercise_batches(
        language,
        log,
        [(
            Relation::NumericLiteral,
            "ryo_language::author::concepts::decoded::service::Binary64Writer.binary64_text",
        )],
        [("1, 2.0, 3j, True\n", [2]), ("1.25\n", [1])],
    );
}

/// Verify the selected relation output while the provider lends this file.
struct WriterClocks<'a, const N: usize> {
    /// Input text used for mismatch reports.
    source: &'a str,
    /// Completed file deliveries.
    visits: &'a mut usize,
    /// Instrumentation events for this file.
    log: &'a PointLog,
    /// Observed writers.
    writers: [(Relation, &'static str); N],
    /// Observed expected.
    expected: [usize; N],
    /// Observed clocks.
    clocks: [usize; N],
}
impl<const N: usize> CheckFile for WriterClocks<'_, N> {
    fn inspect(
        self,
        file: NumberedFile<'_>,
        _symbols: &mut Symbols,
        facts: &mut impl FileFactsServicePort,
    ) {
        let Self {
            source,
            visits,
            log,
            writers,
            expected,
            clocks,
        } = self;
        *visits += 1;
        for (((relation, point), count), calls) in writers.into_iter().zip(expected).zip(clocks) {
            assert_eq!(log.scope_count(point), 0, "unused {relation:?}");
            let demand = super::conformance::all_columns_demand(relation);
            let mut first = ColumnSink::default();
            let mut second = ColumnSink::default();
            for (round, rows) in [(1, &mut first), (2, &mut second)] {
                let answer = tables_fake::fill(facts, relation, &demand, file.fact_words, rows);
                assert_eq!(
                    answer,
                    FactAnswer::Answered(super::relations::all_columns_extent(relation)),
                    "{relation:?}"
                );
                assert_eq!(
                    rows.columns.first().map(Vec::len),
                    Some(count),
                    "{relation:?} on {source}"
                );
                assert_eq!(
                    log.scope_count(point),
                    round * calls,
                    "measurement calls per request for {relation:?}"
                );
            }
            assert_eq!(
                first.columns, second.columns,
                "same ordered {relation:?} rows"
            );
        }
    }
}

/// Verify the selected relation output while the provider lends this file.
struct KeyWriters<'a> {
    /// Completed file deliveries.
    visits: &'a mut usize,
    /// Instrumentation events for this file.
    log: &'a PointLog,
}
impl KeyWriters<'_> {
    /// Compare keyed rows to a full read.
    fn inspect(self, file: &mut NumberedFile<'_>, facts: &mut impl FileFactsServicePort) {
        let Self { visits, log } = self;
        *visits += 1;
        for (relation, key_column, point) in keyed_writers() {
            let mut all = ColumnSink::default();
            let whole = tables_fake::fill(
                facts,
                relation,
                &super::conformance::all_columns_demand(relation),
                file.fact_words,
                &mut all,
            );
            assert_eq!(
                whole,
                FactAnswer::Answered(FillExtent::Asked),
                "whole {relation:?}"
            );
            assert_eq!(
                log.scope_count(point),
                0,
                "whole bypasses keyed {relation:?}"
            );
            let ordinal = ryo_provider_fixtures::catalog(QuietKit)
                .columns(relation)
                .iter()
                .position(|column| *column == key_column);
            let selected = ordinal.and_then(|at| all.columns.get(at).zip(u32::try_from(at).ok()));
            let mut requests = 0;
            let populated = selected
                .into_iter()
                .filter_map(|(keys, number)| keys.first().map(|key| (keys, number, key)));
            for (keys, number, key) in populated {
                let expected: Vec<Vec<_>> = all
                    .columns
                    .iter()
                    .map(|cells| {
                        cells
                            .iter()
                            .zip(keys)
                            .filter_map(|(cell, candidate)| (candidate == key).then_some(*cell))
                            .collect()
                    })
                    .collect();
                let empty = vec![Vec::new(); all.columns.len()];
                for (value, wanted) in [
                    (*key, &expected),
                    (*key, &expected),
                    (CellWord::from(u64::MAX), &empty),
                ] {
                    let demand = Demand::Key {
                        column: ColumnNumber::from(number),
                        key: value,
                    };
                    let mut rows = ColumnSink::default();
                    let answer =
                        tables_fake::fill(facts, relation, &demand, file.fact_words, &mut rows);
                    requests += 1;
                    assert_eq!(
                        answer,
                        FactAnswer::Answered(FillExtent::Asked),
                        "keyed {relation:?}"
                    );
                    assert_eq!(&rows.columns, wanted, "{relation:?} request {requests}");
                    assert_eq!(
                        log.scope_count(point),
                        requests,
                        "one batch per {relation:?} request"
                    );
                }
            }
            assert_eq!(requests, 3, "expected a populated {relation:?} key");
        }
    }
}

/// Verify the selected relation output while the provider lends this file.
struct ExpressionStages<'a> {
    /// Completed file deliveries.
    visits: &'a mut usize,
    /// Instrumentation events for this file.
    log: &'a PointLog,
}
impl ExpressionStages<'_> {
    /// Check expression table reuse.
    fn inspect(self, file: &mut NumberedFile<'_>, facts: &mut impl FileFactsServicePort) {
        let Self { visits, log } = self;
        *visits += 1;
        let preparation = "ryo_python::domain::model::service::KeyTablePreparer.prepare_key_table";
        assert_eq!(log.scope_count(preparation), 0, "unused key tables");
        for (relation, point, tables) in [
            (
                Relation::ConstantKey,
                "ryo_python::domain::key_facts::service::KeyFactsService.keyed",
                1,
            ),
            (
                Relation::ExpressionType,
                "ryo_python::domain::type_facts::service::TypeFactsService.resolutions",
                1,
            ),
            (
                Relation::ExpressionShape,
                "ryo_python::domain::shape_facts::service::ShapeFactsService.shapes",
                2,
            ),
        ] {
            assert_eq!(log.scope_count(point), 0, "unused {relation:?}");
            let mut all = ColumnSink::default();
            let answer = tables_fake::fill(
                facts,
                relation,
                &super::conformance::all_columns_demand(relation),
                file.fact_words,
                &mut all,
            );
            assert!(
                matches!(answer, FactAnswer::Answered(_)),
                "whole {relation:?}: {answer:?}"
            );
            assert_eq!(
                log.scope_count(preparation),
                tables,
                "table for {relation:?}"
            );
            assert_eq!(log.scope_count(point), 1, "first {relation:?}");
            assert_eq!(
                all.columns.first().map(Vec::len),
                Some(1),
                "one node id for {relation:?}"
            );
            for key in all.columns.iter().take(1).flatten() {
                let demand = Demand::Key {
                    column: ColumnNumber::from(0_u32),
                    key: *key,
                };
                let mut selected = ColumnSink::default();
                let keyed =
                    tables_fake::fill(facts, relation, &demand, file.fact_words, &mut selected);
                assert!(
                    matches!(keyed, FactAnswer::Answered(_)),
                    "keyed {relation:?}: {keyed:?}"
                );
                assert_eq!(all.columns, selected.columns, "same node for {relation:?}");
                assert_eq!(
                    log.scope_count(preparation),
                    tables,
                    "reused table for {relation:?}"
                );
                assert_eq!(log.scope_count(point), 1, "reused {relation:?}");
            }
        }
    }
}

/// Verify the selected relation output while the provider lends this file.
struct RowWriters<'a> {
    /// Observed terminals.
    terminals: &'a mut ColumnSink,
    /// Observed annotations.
    annotations: &'a mut ColumnSink,
}
impl RowWriters<'_> {
    /// Count terminal and annotation rows.
    fn inspect(self, file: &mut NumberedFile<'_>, facts: &mut impl FileFactsServicePort) {
        let Self {
            terminals,
            annotations,
        } = self;
        for (relation, sink) in [
            (Relation::FunctionTerminal, terminals),
            (Relation::AnnotationEvaluation, annotations),
        ] {
            let answer = tables_fake::fill(
                facts,
                relation,
                &super::conformance::all_columns_demand(relation),
                file.fact_words,
                sink,
            );
            assert!(
                matches!(answer, FactAnswer::Answered(_)),
                "{relation:?}: {answer:?}"
            );
        }
    }
}

/// Verify the selected relation output while the provider lends this file.
struct SemanticStages<'a> {
    /// Completed file deliveries.
    visits: &'a mut usize,
    /// Instrumentation events for this file.
    log: &'a PointLog,
    /// Observed lexical.
    lexical: Vec<&'static str>,
    /// Observed resolution.
    resolution: Vec<&'static str>,
    /// Observed flow.
    flow: Vec<&'static str>,
}
impl SemanticStages<'_> {
    /// Check the order of semantic passes.
    fn inspect(self, file: &mut NumberedFile<'_>, facts: &mut impl FileFactsServicePort) {
        let Self {
            visits,
            log,
            lexical,
            resolution,
            flow,
        } = self;
        *visits += 1;
        let mut expected = Vec::new();
        for (relation, stages) in [
            (Relation::SourceLocation, [].as_slice()),
            (Relation::Defines, lexical.as_slice()),
            (Relation::Resolves, resolution.as_slice()),
            (Relation::BindingRead, flow.as_slice()),
        ] {
            expected.extend_from_slice(stages);
            let mut first = ColumnSink::default();
            let mut second = ColumnSink::default();
            for sink in [&mut first, &mut second] {
                let answer = tables_fake::fill(
                    facts,
                    relation,
                    &super::conformance::all_columns_demand(relation),
                    file.fact_words,
                    sink,
                );
                assert!(
                    matches!(answer, FactAnswer::Answered(_)),
                    "{relation:?}: {answer:?}"
                );
                assert_eq!(
                    log.semantic_passes().as_slice(),
                    expected.as_slice(),
                    "{relation:?}"
                );
            }
            assert!(
                first.columns.first().is_some_and(|rows| !rows.is_empty()),
                "{relation:?}"
            );
            assert_eq!(first.columns, second.columns, "repeated {relation:?}");
        }
    }
}

/// Verify the selected relation output while the provider lends this file.
struct Exists;
impl CheckFile for Exists {
    fn inspect(
        self,
        file: NumberedFile<'_>,
        _symbols: &mut Symbols,
        facts: &mut impl FileFactsServicePort,
    ) {
        let mut sink = ColumnSink::default();
        let answer = tables_fake::fill(
            facts,
            Relation::Defines,
            &Demand::Exists,
            file.fact_words,
            &mut sink,
        );
        assert!(
            matches!(answer, FactAnswer::Answered(_)),
            "points walk Defines fill must answer: {answer:?}"
        );
        sink.recycle();
    }
}

/// Verify the selected relation output while the provider lends this file.
struct Embedded<'a> {
    /// Output columns retained between calls.
    sink: &'a mut ColumnSink,
    /// Source of the interpolation probe.
    source: &'a str,
}
impl Embedded<'_> {
    /// Read the interpolated expressions.
    fn inspect(self, file: &mut NumberedFile<'_>, facts: &mut impl FileFactsServicePort) {
        let Self { sink, source } = self;
        let relation = Relation::EmbeddedExpression;
        let answer = tables_fake::fill(
            facts,
            relation,
            &super::conformance::all_columns_demand(relation),
            file.fact_words,
            sink,
        );
        assert!(
            matches!(answer, FactAnswer::Answered(_)),
            "embedded fill for {source}: {answer:?}"
        );
    }
}

/// Distinct inputs for the same file-delivery assertion.
enum ReaderProbe<'a> {
    /// Read the interpolated expressions.
    Embedded(Embedded<'a>),
    /// Compare keyed rows to a full read.
    KeyWriters(KeyWriters<'a>),
    /// Check expression table reuse.
    ExpressionStages(ExpressionStages<'a>),
    /// Check the order of semantic passes.
    SemanticStages(SemanticStages<'a>),
    /// Count terminal and annotation rows.
    RowWriters(RowWriters<'a>),
}
impl CheckFile for ReaderProbe<'_> {
    fn inspect(
        self,
        mut file: NumberedFile<'_>,
        _symbols: &mut Symbols,
        facts: &mut impl FileFactsServicePort,
    ) {
        match self {
            Self::Embedded(probe) => probe.inspect(&mut file, facts),
            Self::KeyWriters(probe) => probe.inspect(&mut file, facts),
            Self::ExpressionStages(probe) => probe.inspect(&mut file, facts),
            Self::SemanticStages(probe) => probe.inspect(&mut file, facts),
            Self::RowWriters(probe) => probe.inspect(&mut file, facts),
        }
    }
}
