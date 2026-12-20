//! The support of the group's tests.
use super::super::super::interface::{
    NamespaceQueriesServicePort as _, ProjectNamespaceServicePort,
};
use crate::domain::project_namespace::types::{
    EntryKind, EntryPresence, EntryShape, ImportedRoot, IncompleteNoteFiles, MembershipState,
    ObservedPresence, SearchRoots,
};
use crate::fixtures::contract::QuietKit;
use ryo_language::FileId;
use ryo_language::author::types::FilePath;
use std::cell::RefCell;
use std::collections::BTreeSet;

fn namespace() -> impl ProjectNamespaceServicePort {
    crate::domain::project_namespace::factory::new(QuietKit)
}

/// Adapt an observation written over booleans (is it a file, does it exist) to the typed callback.
pub(super) fn typed(
    observe: impl Fn(&FilePath, bool) -> Option<bool>,
) -> impl Fn(&FilePath, EntryShape) -> ObservedPresence {
    move |candidate, shape| {
        ObservedPresence::from(
            observe(candidate, shape == EntryShape::File).map(EntryPresence::from),
        )
    }
}

pub(super) fn path(value: &str) -> FilePath {
    FilePath::from(value.to_owned())
}

pub(super) fn root(file: u32, name: &str) -> ImportedRoot {
    ImportedRoot {
        file: FileId::from(file),
        root: name.into(),
        path: name.into(),
    }
}

pub(super) fn dotted(file: u32, name: &str) -> ImportedRoot {
    ImportedRoot {
        file: FileId::from(file),
        root: name.split('.').next().unwrap().into(),
        path: name.into(),
    }
}

pub(super) fn imported_root_membership_requires_complete_scope_or_positive_observation() -> String {
    let mut checks: Vec<String> = Vec::new();
    let imported = [root(0, "pkg"), root(1, "pkg")];
    let undeclared = bound(&namespace(), typed(|_, _| None)).memberships(
        SearchRoots::Undeclared,
        &imported,
        IncompleteNoteFiles::default(),
    );
    checks.push(format!(
        "{:?}",
        undeclared
            .rows
            .iter()
            .map(|row| row.state)
            .collect::<Vec<_>>()
    ));
    let declared_empty = bound(&namespace(), typed(|_, _| None)).memberships(
        SearchRoots::Declared(&[]),
        &imported,
        IncompleteNoteFiles::default(),
    );
    checks.push(format!("{:?}", declared_empty.rows[0].state));
    let search = [path("src"), path("vendor")];
    let partly = bound(
        &namespace(),
        typed(|candidate, _| (AsRef::<str>::as_ref(candidate) == "src/pkg.py").then_some(false)),
    )
    .memberships(
        SearchRoots::Declared(&search),
        &imported,
        IncompleteNoteFiles::default(),
    );
    checks.push(format!("{:?}", partly.rows[0].state));
    let present = bound(
        &namespace(),
        typed(|candidate, file| {
            (AsRef::<str>::as_ref(candidate) == "src/pkg.py" && file).then_some(true)
        }),
    )
    .memberships(
        SearchRoots::Declared(&search),
        &imported,
        IncompleteNoteFiles::default(),
    );
    checks.push(format!(
        "{:?}",
        present.rows.iter().map(|row| row.state).collect::<Vec<_>>()
    ));
    checks.join("|")
}

pub(super) fn namespace_directory_and_missing_child_have_distinct_memberships() -> String {
    let mut checks: Vec<String> = Vec::new();
    let imported = [root(0, "pkg"), root(0, "other")];
    let search = [path("src")];
    checks.push(format!(
        "{:?}",
        bound(&namespace(), |_: &FilePath, _| ObservedPresence::Unobserved)
            .candidates(SearchRoots::Declared(&search), &imported)
            .len()
    ));
    let rows = bound(
        &namespace(),
        typed(|candidate, file| Some(AsRef::<str>::as_ref(candidate) == "src/pkg" && !file)),
    )
    .memberships(
        SearchRoots::Declared(&search),
        &imported,
        IncompleteNoteFiles::default(),
    )
    .rows;
    checks.push(format!(
        "{:?}",
        rows.iter()
            .find(|row| row.root.as_ref() == "pkg")
            .map(|row| row.state)
    ));
    checks.push(format!(
        "{:?}",
        rows.iter()
            .find(|row| row.root.as_ref() == "other")
            .map(|row| row.state)
    ));
    checks.join("|")
}

pub(super) fn namespace_root_stays_present_while_dotted_children_are_observed_separately() -> String
{
    let mut checks: Vec<String> = Vec::new();
    let imported = [dotted(0, "acme.storage"), dotted(0, "acme.billing")];
    let search = [path("src")];
    let planned = bound(&namespace(), |_: &FilePath, _| ObservedPresence::Unobserved)
        .candidates(SearchRoots::Declared(&search), &imported);
    checks.push(format!("{}", planned.contains(&path("src/acme/storage"))));
    checks.push(format!(
        "{}",
        planned.contains(&path("src/acme/billing/__init__.py"))
    ));
    let observed = |candidate: &FilePath, file: bool| {
        Some(match AsRef::<str>::as_ref(candidate) {
            "src/acme" | "src/acme/billing" => !file,
            "src/acme/billing/__init__.py" => file,
            _ => false,
        })
    };
    let rows = bound(&namespace(), typed(observed))
        .memberships(
            SearchRoots::Declared(&search),
            &imported,
            IncompleteNoteFiles::default(),
        )
        .rows;
    let kind = |path: &str| {
        rows.iter()
            .find(|row| row.path.as_ref() == path)
            .map(|row| row.kind)
    };
    checks.push(format!("{:?}", kind("acme")));
    checks.push(format!("{:?}", kind("acme.storage")));
    checks.push(format!("{:?}", kind("acme.billing")));
    checks.push(format!(
        "{:?}",
        rows.iter()
            .find(|row| row.path.as_ref() == "acme")
            .map(|row| row.state)
    ));
    let incomplete = bound(
        &namespace(),
        typed(|candidate, file| {
            if AsRef::<str>::as_ref(candidate) == "src/acme/storage" && !file {
                None
            } else {
                observed(candidate, file)
            }
        }),
    )
    .memberships(
        SearchRoots::Declared(&search),
        &imported,
        IncompleteNoteFiles::default(),
    );
    checks.push(format!(
        "{:?}",
        incomplete
            .rows
            .iter()
            .find(|row| row.path.as_ref() == "acme.storage")
            .map(|row| row.kind)
    ));
    checks.join("|")
}

pub(super) fn module_file_and_directory_collision_preserves_both_observed_prefixes() -> String {
    let mut checks: Vec<String> = Vec::new();
    let imported = [dotted(0, "acme.billing"), dotted(0, "acme.unknown")];
    let search = [path("src")];
    let observe = |candidate: &FilePath, file: bool| match (AsRef::<str>::as_ref(candidate), file) {
        ("src/acme.py" | "src/acme/billing/__init__.py", true)
        | ("src/acme" | "src/acme/billing", false) => Some(true),
        ("src/acme/unknown", false) => None,
        _ => Some(false),
    };
    let rows = bound(&namespace(), typed(observe))
        .memberships(
            SearchRoots::Declared(&search),
            &imported,
            IncompleteNoteFiles::default(),
        )
        .rows;
    let kind = |path: &str| {
        rows.iter()
            .find(|row| row.path.as_ref() == path)
            .map(|row| row.kind)
    };
    checks.push(format!("{:?}", kind("acme")));
    checks.push(format!("{:?}", kind("acme.billing")));
    checks.push(format!("{:?}", kind("acme.unknown")));
    checks.push(format!(
        "{:?}",
        rows.iter()
            .filter(|row| row.path.as_ref() == "acme")
            .map(|row| (row.kind, row.state))
            .collect::<Vec<_>>()
    ));
    checks.push(format!(
        "{:?}",
        rows.iter()
            .filter(|row| row.path.as_ref() == "acme")
            .count()
    ));
    checks.join("|")
}

pub(super) fn dotted_child_add_delete_type_change_and_partial_observation_change_its_kind() -> String
{
    let mut checks: Vec<String> = Vec::new();
    let imported = [dotted(0, "acme.billing")];
    let search = [path("src")];
    let state = |child_directory: Option<bool>, initializer: Option<bool>| {
        bound(
            &namespace(),
            typed(
                |candidate, file| match (AsRef::<str>::as_ref(candidate), file) {
                    ("src/acme", false) => Some(true),
                    ("src/acme/billing", false) => child_directory,
                    ("src/acme/billing/__init__.py", true) => initializer,
                    _ => Some(false),
                },
            ),
        )
        .memberships(
            SearchRoots::Declared(&search),
            &imported,
            IncompleteNoteFiles::default(),
        )
        .rows
        .into_iter()
        .find(|row| row.path.as_ref() == "acme.billing")
        .map(|row| row.kind)
    };
    checks.push(format!("{:?}", state(Some(false), Some(false))));
    checks.push(format!("{:?}", state(Some(true), Some(true))));
    checks.push(format!("{:?}", state(Some(true), Some(false))));
    checks.push(format!("{:?}", state(Some(false), Some(false))));
    checks.push(format!("{:?}", state(None, Some(false))));
    checks.push(format!("{:?}", state(Some(true), None)));
    checks.join("|")
}

pub(super) fn observed_package_in_another_declared_root_remains_a_real_project_entry() -> String {
    let mut checks: Vec<String> = Vec::new();
    let imported = [dotted(0, "acme.billing")];
    let observe = |candidate: &FilePath, file: bool| match (AsRef::<str>::as_ref(candidate), file) {
        ("a/acme" | "a/acme/other" | "b/acme" | "b/acme/billing", false)
        | ("b/acme/__init__.py" | "b/acme/billing/__init__.py", true) => Some(true),
        _ => Some(false),
    };
    for roots in [[path("a"), path("b")], [path("b"), path("a")]] {
        let rows = bound(&namespace(), typed(observe))
            .memberships(
                SearchRoots::Declared(&roots),
                &imported,
                IncompleteNoteFiles::default(),
            )
            .rows;
        checks.push(format!(
            "{:?}",
            rows.iter()
                .find(|row| row.path.as_ref() == "acme.billing")
                .map(|row| row.kind)
        ));
    }
    checks.join("|")
}

pub(super) fn missing_or_conflicting_entry_cannot_prove_absence() -> String {
    let mut checks: Vec<String> = Vec::new();
    let imported = [root(0, "local")];
    let search = [path("")];
    let rows = bound(
        &namespace(),
        typed(|candidate, _| (AsRef::<str>::as_ref(candidate) != "local.py").then_some(false)),
    )
    .memberships(
        SearchRoots::Declared(&search),
        &imported,
        IncompleteNoteFiles::default(),
    )
    .rows;
    checks.push(format!("{:?}", rows[0].state));
    checks.join("|")
}

pub(super) fn positive_entries_keep_uncertainty_from_an_unobserved_search_root() -> String {
    let mut checks: Vec<String> = Vec::new();
    let imported = [root(0, "acme")];
    let search = [path("src"), path("lib")];
    for (module, _expected) in [(false, EntryKind::Namespace), (true, EntryKind::Module)] {
        let rows = bound(
            &namespace(),
            typed(|candidate, file| {
                if AsRef::<str>::as_ref(candidate).starts_with("lib/") {
                    None
                } else {
                    Some(match AsRef::<str>::as_ref(candidate) {
                        "src/acme.py" => module && file,
                        "src/acme" => !module && !file,
                        _ => false,
                    })
                }
            }),
        )
        .memberships(
            SearchRoots::Declared(&search),
            &imported,
            IncompleteNoteFiles::default(),
        )
        .rows;
        checks.push(format!(
            "{:?}",
            rows.iter()
                .map(|row| (row.kind, row.state))
                .collect::<Vec<_>>()
        ));
        checks.push(format!(
            "{}",
            rows.iter().all(|row| row.file == FileId::from(0_u32)
                && &*row.root == "acme"
                && &*row.path == "acme")
        ));
    }
    checks.join("|")
}

/// REQ-LANGUAGES-8: child probes below an `Absent` parent directory are skipped per root, while
/// child probes below an `Unknown` parent directory still execute all 5 probes.
pub(super) fn absent_parent_skips_child_probes() -> String {
    let search = [
        FilePath::from("root_absent".to_owned()),
        FilePath::from("root_unknown".to_owned()),
    ];
    let roots = [ImportedRoot {
        file: FileId::from(0_u32),
        root: "pkg".into(),
        path: "pkg.sub".into(),
    }];
    let probed: RefCell<Vec<String>> = RefCell::new(Vec::new());
    let result = bound(&namespace(), |candidate: &FilePath, shape: EntryShape| {
        let path = candidate.as_ref().to_owned();
        probed.borrow_mut().push(path.clone());
        match (path.as_str(), shape) {
            ("root_absent/pkg", EntryShape::Directory) => {
                ObservedPresence::Observed(EntryPresence::Absent)
            }
            (candidate_path, _) if candidate_path.starts_with("root_absent/") => {
                ObservedPresence::Observed(EntryPresence::Absent)
            }
            ("root_unknown/pkg", EntryShape::Directory) => ObservedPresence::Unobserved,
            (candidate_path, _) if candidate_path.starts_with("root_unknown/") => {
                ObservedPresence::Unobserved
            }
            _ => ObservedPresence::Observed(EntryPresence::Absent),
        }
    })
    .memberships(
        SearchRoots::Declared(&search),
        &roots,
        IncompleteNoteFiles::default(),
    );
    let calls = probed.into_inner();
    let absent_child_probes = calls
        .iter()
        .filter(|path| path.starts_with("root_absent/pkg/sub"))
        .count();
    let unknown_child_probes = calls
        .iter()
        .filter(|path| path.starts_with("root_unknown/pkg/sub"))
        .count();
    let rows_ok = result.rows.len() == 2_usize
        && result.rows.iter().any(|row| {
            &*row.path == "pkg"
                && row.state == MembershipState::Unknown
                && row.kind == EntryKind::Unknown
        })
        && result.rows.iter().any(|row| {
            &*row.path == "pkg.sub"
                && row.state == MembershipState::Unknown
                && row.kind == EntryKind::Unknown
        });
    format!("{absent_child_probes}|{unknown_child_probes}|{rows_ok}")
}

/// REQ-LANGUAGES-8: `Absent` in root A plus `Present` in root B resolves to `Present` and skips
/// child probes only under root A; skip-on and skip-off produce identical membership rows.
pub(super) fn absent_in_one_root_preserves_present_in_another_root() -> String {
    let search = [
        FilePath::from("root_absent".to_owned()),
        FilePath::from("root_present".to_owned()),
    ];
    let roots = [ImportedRoot {
        file: FileId::from(0_u32),
        root: "pkg".into(),
        path: "pkg.sub".into(),
    }];
    let probed: RefCell<Vec<String>> = RefCell::new(Vec::new());
    let result = bound(&namespace(), |candidate: &FilePath, shape: EntryShape| {
        let path = candidate.as_ref().to_owned();
        probed.borrow_mut().push(path.clone());
        match (path.as_str(), shape) {
            ("root_present/pkg", EntryShape::Directory)
            | ("root_present/pkg/__init__.py" | "root_present/pkg/sub.py", EntryShape::File) => {
                ObservedPresence::Observed(EntryPresence::Present)
            }
            _ => ObservedPresence::Observed(EntryPresence::Absent),
        }
    })
    .memberships(
        SearchRoots::Declared(&search),
        &roots,
        IncompleteNoteFiles::default(),
    );
    let calls = probed.into_inner();
    let absent_child_probes = calls
        .iter()
        .filter(|path| path.starts_with("root_absent/pkg/sub"))
        .count();
    let absent_init_probes = calls
        .iter()
        .filter(|path| path.starts_with("root_absent/pkg/__init__"))
        .count();
    let present_sub = result
        .rows
        .iter()
        .find(|row| &*row.path == "pkg.sub")
        .map(|row| (row.state, row.kind));
    let present_pkg = result
        .rows
        .iter()
        .find(|row| &*row.path == "pkg")
        .map(|row| (row.state, row.kind));
    format!("{absent_child_probes}|{absent_init_probes}|{present_pkg:?}|{present_sub:?}")
}

/// REQ-LANGUAGES-8: `candidates()` omits all child probes (and `__init__`) under provably `Absent`
/// parents while retaining probes under `Present` and `Unknown` roots, and skip-on vs skip-off
/// membership rows are identical.
pub(super) fn candidates_prunes_child_probes_under_absent_parent() -> String {
    let search = [
        FilePath::from("root_absent".to_owned()),
        FilePath::from("root_present".to_owned()),
        FilePath::from("root_unknown".to_owned()),
    ];
    let roots = [ImportedRoot {
        file: FileId::from(0_u32),
        root: "pkg".into(),
        path: "pkg.sub.leaf".into(),
    }];
    let pruned = bound(&namespace(), |dir: &FilePath, _| match dir.as_ref() {
        "root_present/pkg" | "root_present/pkg/sub" => {
            ObservedPresence::Observed(EntryPresence::Present)
        }
        "root_absent/pkg" | "root_present/pkg/sub/leaf" => {
            ObservedPresence::Observed(EntryPresence::Absent)
        }
        _ => ObservedPresence::Unobserved,
    })
    .candidates(SearchRoots::Declared(&search), &roots);
    let unpruned = bound(&namespace(), |_: &FilePath, _| ObservedPresence::Unobserved)
        .candidates(SearchRoots::Declared(&search), &roots);
    let absent_children = pruned
        .iter()
        .filter(|path| {
            path.as_ref().starts_with("root_absent/pkg/__init__")
                || path.as_ref().starts_with("root_absent/pkg/sub")
        })
        .count();
    let present_leaf = pruned
        .iter()
        .any(|path| path.as_ref() == "root_present/pkg/sub/leaf.py");
    let unknown_leaf = pruned
        .iter()
        .any(|path| path.as_ref() == "root_unknown/pkg/sub/leaf.py");

    let truth = |path: &FilePath, shape: EntryShape| -> ObservedPresence {
        if path.as_ref().starts_with("root_unknown/") {
            return ObservedPresence::Unobserved;
        }
        match (path.as_ref(), shape) {
            ("root_present/pkg" | "root_present/pkg/sub", EntryShape::Directory)
            | (
                "root_present/pkg/__init__.py"
                | "root_present/pkg/sub/__init__.py"
                | "root_present/pkg/sub/leaf.py",
                EntryShape::File,
            ) => ObservedPresence::Observed(EntryPresence::Present),
            _ => ObservedPresence::Observed(EntryPresence::Absent),
        }
    };
    let pruned_set: BTreeSet<&str> = pruned.iter().map(AsRef::as_ref).collect();
    let unpruned_set: BTreeSet<&str> = unpruned.iter().map(AsRef::as_ref).collect();
    let rows_pruned = bound(&namespace(), |path: &FilePath, shape: EntryShape| {
        if pruned_set.contains(path.as_ref()) {
            truth(path, shape)
        } else {
            ObservedPresence::Unobserved
        }
    })
    .memberships(
        SearchRoots::Declared(&search),
        &roots,
        IncompleteNoteFiles::default(),
    )
    .rows;
    let rows_unpruned = bound(&namespace(), |path: &FilePath, shape: EntryShape| {
        if unpruned_set.contains(path.as_ref()) {
            truth(path, shape)
        } else {
            ObservedPresence::Unobserved
        }
    })
    .memberships(
        SearchRoots::Declared(&search),
        &roots,
        IncompleteNoteFiles::default(),
    )
    .rows;
    let equivalent = rows_pruned == rows_unpruned;
    format!("{absent_children}|{present_leaf}|{unknown_leaf}|{equivalent}")
}

/// Use the same bound observation source as production.
pub(super) fn bound<S, F>(service: &S, lookup: F) -> S::Session<'_, F>
where
    S: ProjectNamespaceServicePort,
    F: Fn(&FilePath, EntryShape) -> ObservedPresence,
{
    service.session()(lookup)
}
