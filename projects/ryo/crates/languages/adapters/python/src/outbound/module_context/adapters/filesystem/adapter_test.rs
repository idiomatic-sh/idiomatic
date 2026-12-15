//! The filesystem adapter runs the `module_context` port's contract: the shared cases, then the cases specific to it.

use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::fixtures::contract::module_context;
use crate::outbound::module_context::fixtures::contract::{check, request};
use crate::outbound::module_context::interface::ModuleContextOutboundPort as _;
use ryo_language::{
    DependencyFingerprint, GivenProjectInventory, ProjectDependencyState, ProjectError,
    ProjectInventoryCompleteness, Repository, RootPath,
};

/// Which Given repository a row looks up.
#[derive(Clone, Copy, Debug)]
enum Given {
    /// Packages whose names hold dots.
    DottedNames,
    /// A package below a namespace directory that is not part of the package.
    NamespacePrefix,
    /// Disk mode with `<root>/__init__.py` present stays within the repository root.
    DiskRootInitPy,
    /// Given mode with `Partial` inventory marks unlisted markers as partial (`Unknown`).
    PartialInventory,
}

/// The rows the lookup answers.
type Value = usize;
type Failure = ProjectError;

/// The rows of what is specific to this adapter.
const CASES: &[Case<Given, Value, Failure>] = &[
    Case {
        name: CaseName("given_raw_names_preserve_dotted_packages_modules_and_stub_extension"),
        word: Word::Succeeds,
        input: || Given::DottedNames,
        expect: Expect::Value(4),
    },
    Case {
        name: CaseName("given_namespace_prefix_does_not_become_the_package_root_name"),
        word: Word::Succeeds,
        input: || Given::NamespacePrefix,
        expect: Expect::Value(4),
    },
    Case {
        name: CaseName("disk_mode_never_walks_above_repo_root_when_root_init_py_exists"),
        word: Word::Succeeds,
        input: || Given::DiskRootInitPy,
        expect: Expect::Value(0),
    },
    Case {
        name: CaseName("given_partial_inventory_marks_unlisted_marker_as_partial"),
        word: Word::Succeeds,
        input: || Given::PartialInventory,
        expect: Expect::Value(0),
    },
];

/// The rows the adapter answers for a Given repository of these files.
fn rows(
    files: &[&str],
) -> Result<Vec<crate::domain::module_context::types::ModuleIdentity>, ProjectError> {
    let owned = request(Repository::Given, files);
    let contexts = module_context().resolve(&owned.as_request())?;
    assert!(!contexts.partial.0);
    Ok(contexts.rows)
}

fn disk_root_init_py() -> Result<Value, Failure> {
    let temp = tempfile::tempdir().map_err(|err| ProjectError::Context {
        reason: ryo_language::ToolMessage::from(err.to_string()),
    })?;
    let outer = temp.path();
    let repo = outer.join("repo");
    let pkg = repo.join("pkg");
    std::fs::create_dir_all(&pkg).map_err(|err| ProjectError::Context {
        reason: ryo_language::ToolMessage::from(err.to_string()),
    })?;
    for (file, body) in [
        (outer.join("__init__.py"), "# outside repo\n"),
        (repo.join("__init__.py"), "# root init\n"),
        (pkg.join("__init__.py"), "# pkg init\n"),
        (pkg.join("mod.py"), "x = 1\n"),
    ] {
        std::fs::write(file, body).map_err(|err| ProjectError::Context {
            reason: ryo_language::ToolMessage::from(err.to_string()),
        })?;
    }
    let mut owned = request(Repository::Disk, &["pkg/mod.py"]);
    owned.root = RootPath::from(repo.to_string_lossy().into_owned());
    let req = owned.as_request();
    let contexts = module_context().resolve(&req)?;
    assert!(
        contexts.partial.0,
        "root __init__.py yields partial/Unknown"
    );
    assert!(
        contexts
            .consulted
            .iter()
            .all(|dep| !dep.path.as_ref().starts_with("..")),
        "Disk mode must never consult markers above repository root: {:?}",
        contexts.consulted
    );
    assert!(
        contexts.consulted.iter().any(|dep| matches!(
            dep.state,
            ProjectDependencyState::Present(fp) if fp != DependencyFingerprint::from(0_u128)
        )),
        "consulted present markers must carry non-zero content fingerprints"
    );
    assert_eq!(
        module_context().directory_presence(&req, &ryo_language::FilePath::from("pkg".to_owned())),
        Some(crate::domain::project_namespace::types::EntryPresence::Present),
        "existing directory on disk must report Present"
    );
    assert_eq!(
        module_context()
            .directory_presence(&req, &ryo_language::FilePath::from("absent_dir".to_owned())),
        Some(crate::domain::project_namespace::types::EntryPresence::Absent),
        "missing directory on disk must report Absent for REQ-LANGUAGES-8 child probe pruning"
    );
    Ok(contexts.rows.len())
}

fn subject(given: Given) -> Result<Value, Failure> {
    match given {
        Given::DottedNames => {
            let rows = rows(&[
                "pkg.with.dot/__init__.py",
                "pkg.with.dot/mod.name.pyi",
                "pkg.with.dot/sub.package/__init__.py",
                "pkg.with.dot/sub.package/worker.py",
                "standalone.dot/script.py",
            ])?;
            let observed = rows
                .iter()
                .map(|row| {
                    format!(
                        "{} {} {} {} {}",
                        u32::from(row.file),
                        row.path.0,
                        row.module_name.0,
                        row.package_name.0,
                        row.package_root_name.0
                    )
                })
                .collect::<Vec<_>>();
            assert_eq!(
                observed,
                [
                    "0 pkg.with.dot.__init__ __init__ pkg.with.dot pkg.with.dot",
                    "1 pkg.with.dot.mod.name mod.name pkg.with.dot pkg.with.dot",
                    "2 pkg.with.dot.sub.package.__init__ __init__ sub.package pkg.with.dot",
                    "3 pkg.with.dot.sub.package.worker worker sub.package pkg.with.dot",
                ]
            );
            assert!(rows.iter().all(|row| !row.module_name.0.contains('/')
                && !row.package_name.0.contains('/')
                && !row.package_root_name.0.contains('/')));
            Ok(rows.len())
        }
        Given::NamespacePrefix => {
            let rows = rows(&[
                "namespace/pkg.root/__init__.py",
                "namespace/pkg.root/child.name/__init__.py",
                "namespace/pkg.root/child.name/__main__.py",
                "namespace/pkg.root/worker.pyi",
            ])?;
            for row in &rows {
                assert_eq!(row.package_root_name.0, "pkg.root");
                assert!(row.path.0.starts_with("pkg.root."));
                assert!(!row.path.0.contains("namespace"));
            }
            assert_eq!(rows[2].package_name.0, "child.name");
            assert_eq!(rows[2].module_name.0, "__main__");
            Ok(rows.len())
        }
        Given::DiskRootInitPy => disk_root_init_py(),
        Given::PartialInventory => {
            let mut owned = request(Repository::Given, &["pkg/mod.py"]);
            owned.given_inventory = GivenProjectInventory {
                entries: Vec::new(),
                completeness: ProjectInventoryCompleteness::Partial,
            };
            let contexts = module_context().resolve(&owned.as_request())?;
            assert!(
                contexts.partial.0,
                "Partial Given inventory must treat unlisted __init__.py as Unknown"
            );
            Ok(contexts.rows.len())
        }
    }
}

#[test]
fn succeeds() {
    check(&module_context());
    run(CASES, Word::Succeeds, subject);
    let wiring = [Case {
        name: CaseName("selected_inventory_receives_each_python_source"),
        word: Word::Succeeds,
        input: || std::sync::atomic::AtomicUsize::new(0),
        expect: Expect::Value(2),
    }];
    run(&wiring, Word::Succeeds, |input| {
        Ok::<_, ()>(selected_inventory_receives_each_python_source(&input))
    });
}

/// Record inventory lookups while preserving the production package decisions.
struct RecordingInventory<'a, V> {
    /// The inventory selected for this worker.
    inner: V,
    /// Number of source files examined.
    calls: &'a std::sync::atomic::AtomicUsize,
}

impl<V: crate::domain::module_context::interface::InventoryContextServicePort>
    crate::domain::module_context::interface::InventoryContextServicePort
    for RecordingInventory<'_, V>
{
    fn given(
        &self,
        file: &std::path::Path,
        files: &std::collections::BTreeSet<std::path::PathBuf>,
        completeness: ProjectInventoryCompleteness,
    ) -> crate::domain::module_context::types::ModuleDecision {
        let _previous = self
            .calls
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        self.inner.given(file, files, completeness)
    }
}

fn selected_inventory_receives_each_python_source(calls: &std::sync::atomic::AtomicUsize) -> usize {
    use crate::domain::module_context::interface::ModuleContextServicePort as _;
    use crate::fixtures::contract::QuietKit;
    use std::sync::atomic::Ordering;

    let owned = request(
        Repository::Given,
        &["pkg/__init__.py", "pkg/mod.py", "pkg/doc.txt"],
    );
    let req = owned.as_request();
    let expected = ["pkg.__init__", "pkg.mod"];
    let baseline = module_context().resolve(&req).expect("complete package");
    assert_eq!(
        baseline
            .rows
            .iter()
            .map(|row| row.path.0.as_str())
            .collect::<Vec<_>>(),
        expected
    );
    let context = crate::domain::module_context::factory::new(QuietKit);
    let inventory = RecordingInventory {
        inner: context.inventory(),
        calls,
    };
    let adapter = super::factory::new(context, inventory, QuietKit);
    assert_eq!(adapter.resolve(&req).expect("complete package"), baseline);
    calls.load(Ordering::Relaxed)
}
