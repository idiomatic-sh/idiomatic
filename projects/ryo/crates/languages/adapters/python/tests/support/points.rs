//! Telemetry contract for `ryo_python`: verifies strict LIFO `(seq, name)` span nesting,
//! empty open-span stack after both happy-path and error-path calls (parse errors, `Unsupported`,
//! malformed manifests, `ProjectContext` errors), and non-zero measurement counts including `consulted`.

use super::table_fill::ColumnSink;
use ryo_language::Connected as _;
use ryo_language::{
    ByteSlice, Demand, FactAnswer, FieldRequest, FileId, FilePath, FileTree, GivenProjectInventory,
    Instruments, LanguageNaming, ManifestFile, ManifestText, MeasurementCount, NoteRequest,
    ObservedEntries, OutcomeName, PointName, ProjectError, ProjectFileRows,
    ProjectInventoryCompleteness, ProjectRequest, ProjectSearchScope, Relation, Repository,
    RootPath, SourcePath, Symbols, VisitRequest, WalkError, WalkRequest, WordRequest,
};
use ryo_python::PythonPoint;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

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
        let module_options = "ryo_python::outbound::syntax::adapters::ruff_python_parser::options::service::RuffPasses.module_options";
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
                "ryo_python::outbound::syntax::adapters::ruff_python_parser::writer::service::RuffPasses.write_module"
            )],
            "only the module writer projects the body"
        );
        assert_eq!(
            configuration,
            [Some(
                "ryo_python::outbound::syntax::adapters::ruff_python_parser::walk::service::RuffPasses.parse_module"
            )],
            "one native configuration per module parse"
        );
        for (point, calls) in [
            (
                "ryo_python::outbound::syntax::adapters::ruff_python_parser::walk::service::RuffPasses.parse_module",
                1,
            ),
            (
                "ryo_python::outbound::syntax::adapters::ruff_python_parser::writer::service::RuffPasses.write_module",
                1,
            ),
            (
                "ryo_python::outbound::syntax::adapters::ruff_python_parser::lexical::service::RuffPasses.complete",
                recovery,
            ),
            (
                "ryo_python::outbound::syntax::adapters::ruff_python_parser::future::service::RuffPasses.directives",
                semantic,
            ),
            (
                "ryo_python::outbound::syntax::adapters::ruff_python_parser::scopes::service::RuffPasses.module_scope",
                semantic,
            ),
            (
                "ryo_python::outbound::syntax::adapters::ruff_python_parser::declaration::service::RuffPasses.declarations",
                semantic,
            ),
            (
                "ryo_python::outbound::syntax::adapters::ruff_python_parser::annotation::service::RuffPasses.annotations",
                semantic,
            ),
            (
                "ryo_python::outbound::syntax::adapters::ruff_python_parser::embedded::service::RuffPasses.write_round",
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

    /// Counts how many times `point` entered.
    fn enters(&self, point: PythonPoint) -> usize {
        let wanted = <&str>::from(PointName::from(point));
        let guard = match self.state.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        guard.entered.iter().filter(|name| **name == wanted).count()
    }

    /// Counts how many times `point` left.
    fn leaves(&self, point: PythonPoint) -> usize {
        let wanted = <&str>::from(PointName::from(point));
        let guard = match self.state.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        guard.left.iter().filter(|name| **name == wanted).count()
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

    /// Check the direct parent on every invocation, including repeated fills of the same file.
    fn assert_parents(&self, child: &str, parent: &str, expected: usize) {
        let guard = match self.state.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        let actual = guard
            .parents
            .iter()
            .filter(|&&(name, outer)| name == child && outer == Some(parent))
            .count();
        assert_eq!(
            actual, expected,
            "{child} must run directly inside {parent}"
        );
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
    language: &crate::support::contract::FixtureLanguage<PointLog>,
    log: &PointLog,
) {
    const ATTRIBUTE: &str =
        "ryo_python::domain::expression_fields::service::ExpressionFieldWriter.attribute_fields";
    const MODULE: &str = "ryo_python::outbound::syntax::adapters::ruff_python_parser::writer::service::RuffPasses.write_module";
    const EMBEDDED: &str = "ryo_python::outbound::syntax::adapters::ruff_python_parser::embedded::service::RuffPasses.write_round";
    let mut reader = language.walk().open();
    let mut tree = ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(log.clone()));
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
            },
            naming: LanguageNaming::Detected,
            notes: NoteRequest::Unwanted,
            words: WordRequest::Unwanted,
        };
        let mut sink = ColumnSink::default();
        let walked = reader.visit(request, &mut tree, &mut symbols, &mut |file, _| {
            let relation = Relation::EmbeddedExpression;
            let answer = file.facts.fill(
                relation,
                &super::conformance::all_columns_demand(relation),
                file.fact_words,
                &mut sink,
            );
            assert!(
                matches!(answer, FactAnswer::Answered(_)),
                "embedded fill for {source}: {answer:?}"
            );
        });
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
    language: &crate::support::contract::FixtureLanguage<PointLog>,
    log: &PointLog,
) {
    let mut reader = language.walk().open();
    let mut tree = ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(log.clone()));
    let mut symbols = Symbols::default();
    let source =
        b"from __future__ import annotations\n\ndef f(x: 'int') -> 'str':\n    return str(x)\n";
    let request = VisitRequest {
        request: WalkRequest {
            path: SourcePath::from("pkg/mod.py"),
            file: FileId::from(0_u32),
            source: ByteSlice::from(&source[..]),
            fields: FieldRequest::Wanted,
        },
        naming: LanguageNaming::Detected,
        notes: NoteRequest::Wanted,
        words: WordRequest::Unwanted,
    };
    let walked = reader.visit(request, &mut tree, &mut symbols, &mut |file, _symbols| {
        let mut sink = ColumnSink::default();
        let answer = file.facts.fill(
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
    });
    assert!(walked.is_ok(), "walk should succeed: {walked:?}");
    assert!(
        log.entered_inside(
            "ryo_python::outbound::syntax::adapters::ruff_python_parser::adapter::SyntaxRuffPythonParserAdapter.read",
            <&str>::from(PointName::from(PythonPoint::WalkSyntax))
        ) && log.entered_inside(
            <&str>::from(PointName::from(PythonPoint::WalkFinished)),
            "ryo_python::outbound::syntax::adapters::ruff_python_parser::adapter::SyntaxRuffPythonParserAdapter.read"
        ),
        "WalkFinished must nest strictly inside WalkSyntax"
    );
    assert!(
        log.enters(PythonPoint::WalkModel) >= 1_usize,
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
    exercise_walk_error_points(&mut *reader, &mut tree, &mut symbols, log);
}

/// Exercises error-path span balancing for parse-error and unsupported walk requests.
fn exercise_walk_error_points(
    reader: &mut dyn ryo_language::NumberedReader<Instruments = PointLog>,
    tree: &mut FileTree<PointLog>,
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
        },
        naming: LanguageNaming::Detected,
        notes: NoteRequest::Unwanted,
        words: WordRequest::Unwanted,
    };
    let broken_walked = reader.visit(broken_req, tree, symbols, &mut |_file, _syms| {});
    assert!(
        broken_walked.is_ok(),
        "parse-error walk should complete with diagnostics: {broken_walked:?}"
    );
    assert_eq!(
        log.enters(PythonPoint::WalkSyntax),
        1_usize,
        "parse-error walk should enter WalkSyntax once"
    );
    assert_eq!(
        log.leaves(PythonPoint::WalkSyntax),
        1_usize,
        "parse-error walk should leave WalkSyntax once"
    );
    assert_eq!(
        log.enters(PythonPoint::WalkFinished),
        1_usize,
        "parse-error walk should enter WalkFinished once"
    );
    assert_eq!(
        log.leaves(PythonPoint::WalkFinished),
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
        },
        naming: LanguageNaming::Detected,
        notes: NoteRequest::Unwanted,
        words: WordRequest::Unwanted,
    };
    let unsupported = reader.visit(unsupported_req, tree, symbols, &mut |_, _| {});
    assert_eq!(
        unsupported,
        Err(WalkError::Unsupported),
        "non-Python file must return WalkError::Unsupported"
    );
    assert_eq!(
        log.enters(PythonPoint::WalkSyntax),
        0_usize,
        "Unsupported must return before entering WalkSyntax"
    );
    log.assert_balanced_and_reset("unsupported walk");
}

/// Exercises `ProjectManifest` and `ProjectContext` across happy and error paths.
fn exercise_project_points(
    language: &crate::support::contract::FixtureLanguage<PointLog>,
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
    let observed_entries = ObservedEntries::new(Vec::new());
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
    let mut out = ProjectFileRows::new();
    let resolved = language
        .project()
        .project(&project_request, &mut project_symbols, &mut out);
    assert!(
        resolved.is_ok(),
        "project resolve should succeed: {resolved:?}"
    );
    assert_eq!(
        log.enters(PythonPoint::ProjectManifest),
        1_usize,
        "happy project should enter ProjectManifest once"
    );
    assert_eq!(
        log.leaves(PythonPoint::ProjectManifest),
        1_usize,
        "happy project should leave ProjectManifest once"
    );
    assert_eq!(
        log.enters(PythonPoint::ProjectContext),
        1_usize,
        "happy project should enter ProjectContext once"
    );
    assert_eq!(
        log.leaves(PythonPoint::ProjectContext),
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
    language: &crate::support::contract::FixtureLanguage<PointLog>,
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
    let empty_observed = ObservedEntries::new(Vec::new());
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
    let mut bad_out = ProjectFileRows::new();
    let bad_res = language
        .project()
        .project(&bad_manifest_req, &mut bad_syms, &mut bad_out);
    assert!(
        bad_res.is_ok(),
        "malformed manifest should record refusal without failing project(): {bad_res:?}"
    );
    assert_eq!(
        log.enters(PythonPoint::ProjectManifest),
        1_usize,
        "bad manifest should enter ProjectManifest once"
    );
    assert_eq!(
        log.leaves(PythonPoint::ProjectManifest),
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
    let mut ctx_out = ProjectFileRows::new();
    let ctx_err = language
        .project()
        .project(&bad_ctx_req, &mut ctx_syms, &mut ctx_out);
    assert!(
        matches!(ctx_err, Err(ProjectError::Context { .. })),
        "invalid disk root must return ProjectError::Context: {ctx_err:?}"
    );
    assert_eq!(
        log.enters(PythonPoint::ProjectContext),
        1_usize,
        "project context error should enter ProjectContext once"
    );
    assert_eq!(
        log.leaves(PythonPoint::ProjectContext),
        1_usize,
        "project context error should leave ProjectContext once"
    );
    assert_eq!(
        log.enters(PythonPoint::ProjectManifest),
        0,
        "module identity alone must skip manifest reading"
    );
    log.assert_balanced_and_reset("project context error");
}

/// Verifies every `PythonPoint` enters and leaves in strict LIFO order across happy and error paths.
pub(crate) fn run() {
    use super::contract::FixtureLanguage;
    check_provider(FixtureLanguage::linked);
    check_provider(FixtureLanguage::registered);
}

/// Each route must propagate its own recorder to the walk and project use cases.
fn check_provider(
    build: impl FnOnce(
        PointLog,
    ) -> Result<
        super::contract::FixtureLanguage<PointLog>,
        ryo_language::FixedNamesError,
    >,
) {
    let log = PointLog::default();
    let result = build(log.clone());
    assert!(
        result.is_ok(),
        "Python provider failed to link: {:?}",
        result.err()
    );
    let Ok(language) = result else { return };
    exercise_walk_points(&language, &log);
    exercise_string_rounds(&language, &log);
    exercise_semantic_passes(&language, &log);
    exercise_writers(&language, &log);
    exercise_expression_passes(&language, &log);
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
    language: &crate::support::contract::FixtureLanguage<PointLog>,
    log: &PointLog,
) {
    check_semantic_passes(language, log, "x = 1\nx\n", 1);
    // The nonlocal target skips middle. Rebuild definitions with its corrected owner.
    check_semantic_passes(
        language,
        log,
        "def outer():\n    x = 1\n    def middle():\n        def inner():\n            nonlocal x\n            x += 1\n            return x\n        return inner\n    return middle\n",
        2,
    );
}

/// Exercise each demand twice on exactly the same file and verify the ordered prefix of work.
fn check_semantic_passes(
    language: &crate::support::contract::FixtureLanguage<PointLog>,
    log: &PointLog,
    source: &str,
    definition_passes: usize,
) {
    let mut lexical = vec![
        "ryo_python::domain::model_view::service::ModelBuilder.prepare_lexical",
        "ryo_python::domain::model_lexical::service::LexicalBuilder.build",
        "ryo_python::domain::model_declarations::service::DeclarationsBuilder.build",
    ];
    lexical.extend(std::iter::repeat_n(
        "ryo_python::domain::model_definitions::service::DefinitionsBuilder.build",
        definition_passes,
    ));
    let resolution = ["ryo_python::domain::model_resolution::service::ResolutionBuilder.build"];
    let flow = [
        "ryo_python::domain::model_schedule::service::ModelScheduleService.build",
        "ryo_python::domain::model_flow::service::FlowBuilder.build",
        "ryo_python::domain::model_reaching::service::MutationBuilder.list_mutations",
        "ryo_python::domain::model_frames::service::FrameInterpreter.interpret",
    ];
    let mut reader = language.walk().open();
    let mut tree = ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(log.clone()));
    let mut symbols = Symbols::default();
    let request = VisitRequest {
        request: WalkRequest {
            path: SourcePath::from("model.py"),
            file: FileId::from(0_u32),
            source: ByteSlice::from(source.as_bytes()),
            fields: FieldRequest::Wanted,
        },
        naming: LanguageNaming::Detected,
        notes: NoteRequest::Unwanted,
        words: WordRequest::Unwanted,
    };
    let mut visits = 0_usize;
    let walked = reader.visit(request, &mut tree, &mut symbols, &mut |mut file, _| {
        visits += 1;
        let mut expected = Vec::new();
        let mut keyed = Vec::new();
        for (relation, stages) in [
            (Relation::SourceLocation, [].as_slice()),
            (Relation::Defines, lexical.as_slice()),
            (Relation::Reference, [].as_slice()),
            (Relation::Resolves, resolution.as_slice()),
            (Relation::BindingRead, flow.as_slice()),
        ] {
            expected.extend_from_slice(stages);
            let mut first = ColumnSink::default();
            let mut second = ColumnSink::default();
            for sink in [&mut first, &mut second] {
                let answer = file.facts.fill(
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
            if relation == Relation::Reference {
                assert_eq!(
                    check_keyed_resolutions(&mut file, &first, log, &expected, &mut keyed),
                    Ok(()),
                    "resolved reference keys and columns"
                );
            }
            if relation == Relation::Resolves {
                compare_resolutions(&keyed, &first);
            }
        }
    });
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

/// Compare the existing buffers in order without making a second copy of any column.
fn compare_resolutions(keyed: &[ColumnSink], whole: &ColumnSink) {
    for selected in keyed {
        assert_eq!(
            selected.columns.len(),
            whole.columns.len(),
            "resolution width"
        );
    }
    for (ordinal, column) in whole.columns.iter().enumerate() {
        let cells = keyed
            .iter()
            .flat_map(|sink| sink.columns.get(ordinal).into_iter().flatten());
        assert!(
            cells.eq(column),
            "keyed and whole resolution column {ordinal}"
        );
    }
}

/// Check populated keys before resolution of the complete file.
fn check_keyed_resolutions(
    file: &mut ryo_language::NumberedFile<'_, PointLog>,
    first: &ColumnSink,
    log: &PointLog,
    expected: &[&str],
    keyed: &mut Vec<ColumnSink>,
) -> Result<(), &'static str> {
    use ryo_language::{Catalog as _, CatalogService, Column, ColumnNumber, FillExtent};
    // Use a real occurrence before the whole-file resolution pass. A keyed
    // read shares the lexical model and must not populate global resolution.
    let index = |relation, key| {
        CatalogService
            .columns(relation)
            .iter()
            .position(|column| *column == key)
    };
    let reference = index(
        Relation::Reference,
        Column::Reference(ryo_language::ReferenceColumn::Occurrence),
    )
    .ok_or("missing occurrence column")?;
    let occurrence = index(
        Relation::Resolves,
        Column::Resolves(ryo_language::ResolvesColumn::Occurrence),
    )
    .ok_or("missing occurrence column")?;
    let ordinal = u32::try_from(occurrence).map_err(|_overflow| "invalid column ordinal")?;
    let column = ColumnNumber::from(ordinal);
    let keys = first
        .columns
        .get(reference)
        .ok_or("missing reference column")?;
    let mut resolved = 0_usize;
    let scope = "ryo_python::domain::keyed_rows::service::KeyedRowsService.resolves_rows_of";
    let before = log.scope_count(scope);
    for &key in keys {
        let mut selected = ColumnSink::default();
        let answer = file.facts.fill(
            Relation::Resolves,
            &Demand::Key { column, key },
            file.fact_words,
            &mut selected,
        );
        assert_eq!(
            answer,
            FactAnswer::Answered(FillExtent::Asked),
            "expected keyed resolution"
        );
        assert_eq!(
            log.semantic_passes(),
            expected,
            "keyed resolution shares the lexical model"
        );
        let matches = selected
            .columns
            .get(occurrence)
            .ok_or("missing resolved occurrence")?;
        assert!(
            matches.len() <= 1,
            "duplicate resolution for a single occurrence"
        );
        assert_eq!(
            selected.columns.len(),
            CatalogService.columns(Relation::Resolves).len(),
            "all resolution columns"
        );
        for cells in &selected.columns {
            assert_eq!(cells.len(), matches.len(), "unaligned resolution columns");
        }
        for &returned in matches {
            assert_eq!(returned, key, "resolution of another occurrence");
            resolved += 1;
        }
        keyed.push(selected);
    }
    assert_eq!(
        log.scope_count(scope),
        before + keys.len(),
        "one keyed reader call per occurrence"
    );
    assert!(resolved > 0, "expected at least one resolved reference");
    Ok(())
}

/// Both kinds of functions share a single batch. Unannotated files skip evaluation entirely.
fn exercise_writers(
    language: &crate::support::contract::FixtureLanguage<PointLog>,
    log: &PointLog,
) {
    let mut reader = language.walk().open();
    let mut tree = ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(log.clone()));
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
            },
            naming: LanguageNaming::Detected,
            notes: NoteRequest::Unwanted,
            words: WordRequest::Unwanted,
        };
        let mut terminals = ColumnSink::default();
        let mut annotations = ColumnSink::default();
        let walked = reader.visit(request, &mut tree, &mut symbols, &mut |file, _| {
            for (relation, sink) in [
                (Relation::FunctionTerminal, &mut terminals),
                (Relation::AnnotationEvaluation, &mut annotations),
            ] {
                let answer = file.facts.fill(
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
        });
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
        assert_eq!(log.scope_count("ryo_python::domain::annotation_evaluation::service::AnnotationEvaluationService.rows"),evaluations,"annotation batches for {source}");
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
    language: &crate::support::contract::FixtureLanguage<PointLog>,
    log: &PointLog,
) {
    let mut reader = language.walk().open();
    let mut tree = ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(log.clone()));
    let mut symbols = Symbols::default();
    let request = VisitRequest {
        request: WalkRequest {
            path: SourcePath::from("literal.py"),
            file: FileId::from(0_u32),
            source: ByteSlice::from(b"1\n".as_slice()),
            fields: FieldRequest::Wanted,
        },
        naming: LanguageNaming::Detected,
        notes: NoteRequest::Unwanted,
        words: WordRequest::Unwanted,
    };
    let mut visits = 0_usize;
    let walked = reader.visit(request, &mut tree, &mut symbols, &mut |file, _| {
        visits += 1;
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
            let answer = file.facts.fill(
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
                    column: ryo_language::ColumnNumber::from(0_u32),
                    key: *key,
                };
                let mut selected = ColumnSink::default();
                let keyed = file
                    .facts
                    .fill(relation, &demand, file.fact_words, &mut selected);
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
    });
    assert_eq!(walked, Ok(()), "expression walk");
    assert_eq!(visits, 1, "one expression file");
    log.assert_balanced_and_reset("expression facts");
}

/// Exercise one populated selection, a repeat, and a miss for each semantic key.
fn exercise_keyed_writers(
    language: &crate::support::contract::FixtureLanguage<PointLog>,
    log: &PointLog,
) {
    use ryo_language::{Catalog as _, CatalogService, CellWord, ColumnNumber, FillExtent};
    let request = VisitRequest {
        request: WalkRequest {
            path: SourcePath::from("keys.py"),
            file: FileId::from(0_u32),
            source: ByteSlice::from(b"x = 1\nx = 2\ny = [a for a in b]\nz = x + x\n".as_slice()),
            fields: FieldRequest::Wanted,
        },
        naming: LanguageNaming::Detected,
        notes: NoteRequest::Unwanted,
        words: WordRequest::Unwanted,
    };
    let mut visits = 0_usize;
    let walked = language.walk().open().visit(
        request,
        &mut ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(log.clone())),
        &mut Symbols::default(),
        &mut |file, _| {
            visits += 1;
            for (relation, key_column, point) in keyed_writers() {
                let mut all = ColumnSink::default();
                let whole = file.facts.fill(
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
                let ordinal = CatalogService
                    .columns(relation)
                    .iter()
                    .position(|column| *column == key_column);
                let selected =
                    ordinal.and_then(|at| all.columns.get(at).zip(u32::try_from(at).ok()));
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
                        let answer = file
                            .facts
                            .fill(relation, &demand, file.fact_words, &mut rows);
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
        },
    );
    assert_eq!(walked, Ok(()), "keyed walk");
    assert_eq!(visits, 1, "one keyed file");
    log.assert_balanced_and_reset("keyed rows");
}

/// Catalog keys and production points for the Python semantic writers.
fn keyed_writers() -> [(Relation, ryo_language::Column, &'static str); 6] {
    use ryo_language::Column;
    [
        (
            Relation::BindingRead,
            Column::BindingRead(ryo_language::BindingReadColumn::Name),
            "ryo_python::domain::keyed_rows::service::KeyedRowsService.binding_read_rows_of",
        ),
        (
            Relation::BindingShadow,
            Column::BindingShadow(ryo_language::BindingShadowColumn::Binding),
            "ryo_python::domain::keyed_rows::service::KeyedRowsService.binding_shadow_rows_of",
        ),
        (
            Relation::LookupScope,
            Column::LookupScope(ryo_language::LookupScopeColumn::Reference),
            "ryo_python::domain::keyed_rows::service::KeyedRowsService.lookup_scope_rows_of",
        ),
        (
            Relation::Reference,
            Column::Reference(ryo_language::ReferenceColumn::Occurrence),
            "ryo_python::domain::keyed_rows::service::KeyedRowsService.reference_rows_of",
        ),
        (
            Relation::Resolves,
            Column::Resolves(ryo_language::ResolvesColumn::Occurrence),
            "ryo_python::domain::keyed_rows::service::KeyedRowsService.resolves_rows_of",
        ),
        (
            Relation::Scope,
            Column::Scope(ryo_language::ScopeColumn::Child),
            "ryo_python::domain::keyed_rows::service::KeyedRowsService.scope_rows_of",
        ),
    ]
}

/// One writer per demand, including files without matching syntax.
fn exercise_file_writers(
    language: &crate::support::contract::FixtureLanguage<PointLog>,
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
    exercise_batches(
        language,
        log,
        [(
            Relation::NumericLiteral,
            "ryo_python::domain::numeric_literals::service::NumericLiteralWriter.numeric_literal_rows",
        )],
        [("0x10, 2.0, 1j, True\n", [2]), ("pass\n", [0])],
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
    language: &crate::support::contract::FixtureLanguage<PointLog>,
    log: &PointLog,
    writers: [(Relation, &'static str); N],
    cases: [(&str, [usize; N]); 2],
) {
    let mut reader = language.walk().open();
    let mut tree = ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(log.clone()));
    let mut symbols = Symbols::default();
    for (source, expected) in cases {
        let request = VisitRequest {
            request: WalkRequest {
                path: SourcePath::from("writers.py"),
                file: FileId::from(0_u32),
                source: ByteSlice::from(source.as_bytes()),
                fields: FieldRequest::Wanted,
            },
            naming: LanguageNaming::Detected,
            notes: NoteRequest::Unwanted,
            words: WordRequest::Unwanted,
        };
        let mut visits = 0_usize;
        let walked = reader.visit(request, &mut tree, &mut symbols, &mut |file, _| {
            visits += 1;
            for ((relation, point), count) in writers.into_iter().zip(expected) {
                assert_eq!(log.scope_count(point), 0, "unused {relation:?}");
                let demand = super::conformance::all_columns_demand(relation);
                let mut first = ColumnSink::default();
                let mut second = ColumnSink::default();
                for (round, rows) in [(1, &mut first), (2, &mut second)] {
                    let answer = file.facts.fill(relation, &demand, file.fact_words, rows);
                    assert_eq!(
                        answer,
                        FactAnswer::Answered(super::conformance::all_columns_extent(relation)),
                        "{relation:?}"
                    );
                    assert_eq!(
                        rows.columns.first().map(Vec::len),
                        Some(count),
                        "{relation:?} on {source}"
                    );
                    assert_eq!(
                        log.scope_count(point),
                        round,
                        "one batch per request for {relation:?}"
                    );
                    if relation == Relation::ImplicitSymbol {
                        log.assert_parents(
                            point,
                            "ryo_python::domain::lexical_facts::service::LexicalWriter.implicit_symbol_rows",
                            round,
                        );
                    }
                }
                assert_eq!(
                    first.columns, second.columns,
                    "same ordered {relation:?} rows"
                );
            }
        });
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
    language: &crate::support::contract::FixtureLanguage<PointLog>,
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
    // Resolution prepares requested projections before manifest item dispatch.
    for (projection, expected) in [
        (
            "ryo_python::domain::dependencies::service::DependencyReader.wirings_in",
            1,
        ),
        (
            "ryo_python::domain::packages::service::PackageReader.holdings_in",
            additional,
        ),
        (
            "ryo_python::domain::packages::service::PackageReader.placed_in",
            additional,
        ),
    ] {
        assert_eq!(
            log.scope_count(projection),
            expected,
            "unexpected reads for {projection}"
        );
        log.assert_parents(projection, "language.project.resolve", expected);
    }
    assert_eq!(
        log.scope_count("ryo_python::domain::patterns::service::WorkspaceMatcher.members_of"),
        1 + additional,
        "one membership pass for each dependency and workspace request"
    );
}

/// Reuse the buffers over several literals and a malformed middle segment.
fn exercise_raw_fields(
    language: &crate::support::contract::FixtureLanguage<PointLog>,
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
    language: &crate::support::contract::FixtureLanguage<PointLog>,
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
    language: &crate::support::contract::FixtureLanguage<PointLog>,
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
