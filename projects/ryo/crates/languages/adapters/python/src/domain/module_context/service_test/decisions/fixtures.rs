//! The scenarios of the group: each runs its subject and records what it observed.
use super::super::super::{
    interface::{InventoryContext as _, ModuleContext as _},
    service::ModuleContextService,
    types::{Markers, ModuleDecision},
};
use ryo_language::ProjectInventoryCompleteness;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};

pub(super) fn disk_requests_every_marker_then_retains_initializer_component() -> String {
    let mut observed: Vec<String> = Vec::new();
    let root = Path::new("/boundary");
    let source = Path::new("/boundary/pkg/sub/__init__.py");
    let mut markers = Markers::default();
    observed.push(slashed(
        &ModuleContextService::new(crate::fixtures::contract::QuietKit)
            .disk(root, source, &markers),
    ));
    let _previous_1 = markers
        .0
        .insert("/boundary/pkg/sub/__init__.py".into(), true);
    let _previous_2 = markers.0.insert("/boundary/pkg/__init__.py".into(), true);
    observed.push(slashed(
        &ModuleContextService::new(crate::fixtures::contract::QuietKit)
            .disk(root, source, &markers),
    ));
    let _previous_3 = markers.0.insert("/boundary/__init__.py".into(), false);
    observed.push(format!(
        "{:?}",
        ModuleContextService::new(crate::fixtures::contract::QuietKit).disk(root, source, &markers)
    ));
    observed.join("|")
}

pub(super) fn standalone_is_complete_empty_and_pyi_is_not_a_marker() -> String {
    let mut observed: Vec<String> = Vec::new();
    let markers = Markers(BTreeMap::from([("/root/__init__.py".into(), false)]));
    observed.push(format!(
        "{:?}",
        ModuleContextService::new(crate::fixtures::contract::QuietKit).disk(
            Path::new("/root"),
            Path::new("/root/mod.py"),
            &markers
        )
    ));
    let files = BTreeSet::from([PathBuf::from("__init__.pyi"), PathBuf::from("mod.py")]);
    observed.push(format!(
        "{:?}",
        ModuleContextService::new(crate::fixtures::contract::QuietKit).given(
            Path::new("mod.py"),
            &files,
            ProjectInventoryCompleteness::CompleteWithinDeclaredScope,
        )
    ));
    observed.join("|")
}

pub(super) fn given_knows_nested_packages_but_never_an_unnamed_root_package() -> String {
    let mut observed: Vec<String> = Vec::new();
    let resolver = ModuleContextService::new(crate::fixtures::contract::QuietKit);
    let source = Path::new("pkg/mod.py");
    let mut files = BTreeSet::from([source.to_path_buf()]);
    let complete = ProjectInventoryCompleteness::CompleteWithinDeclaredScope;
    observed.push(format!("{:?}", resolver.given(source, &files, complete)));
    let _package = files.insert("pkg/__init__.py".into());
    observed.push(format!("{:?}", resolver.given(source, &files, complete)));
    let _root = files.insert("__init__.py".into());
    observed.push(format!("{:?}", resolver.given(source, &files, complete)));
    observed.join("|")
}

pub(super) fn paths_above_root_remain_real_relative_dependencies() -> String {
    let mut observed: Vec<String> = Vec::new();
    observed.push(format!(
        "{:?}",
        ModuleContextService::new(crate::fixtures::contract::QuietKit).relative_to(
            Path::new("/boundary/pkg/sub"),
            Path::new("/boundary/pkg/__init__.py")
        )
    ));
    observed.join("|")
}

pub(super) fn raw_basenames_and_directory_components_are_not_filename_stems() -> String {
    let mut observed: Vec<String> = Vec::new();

    let source = Path::new("/boundary/pkg.with.dot/nested.name/mod.with.dot.pyi");
    observed.push(format!(
        "{:?}",
        ModuleContextService::new(crate::fixtures::contract::QuietKit).basenames(source)
    ));
    let markers = Markers(BTreeMap::from([
        (
            "/boundary/pkg.with.dot/nested.name/__init__.py".into(),
            true,
        ),
        ("/boundary/pkg.with.dot/__init__.py".into(), true),
        ("/boundary/__init__.py".into(), false),
    ]));
    observed.push(format!(
        "{:?}",
        ModuleContextService::new(crate::fixtures::contract::QuietKit).disk(
            Path::new("/boundary"),
            source,
            &markers
        )
    ));
    observed.push(format!(
        "{:?}",
        ModuleContextService::new(crate::fixtures::contract::QuietKit)
            .basenames(Path::new("/boundary/pkg.with.dot/__init__.py"))
    ));
    observed.push(format!(
        "{:?}",
        ModuleContextService::new(crate::fixtures::contract::QuietKit)
            .basenames(Path::new("/boundary/pkg/mod.txt"))
    ));
    observed.join("|")
}

pub(super) fn dotted_nonpackage_directory_does_not_create_module_context() -> String {
    let mut observed: Vec<String> = Vec::new();
    let source = Path::new("/boundary/no.package/mod.py");
    let markers = Markers(BTreeMap::from([(
        "/boundary/no.package/__init__.py".into(),
        false,
    )]));
    observed.push(format!(
        "{:?}",
        ModuleContextService::new(crate::fixtures::contract::QuietKit).disk(
            Path::new("/boundary"),
            source,
            &markers
        )
    ));
    let files = BTreeSet::from([PathBuf::from("no.package/mod.py")]);
    observed.push(format!(
        "{:?}",
        ModuleContextService::new(crate::fixtures::contract::QuietKit).given(
            Path::new("no.package/mod.py"),
            &files,
            ProjectInventoryCompleteness::CompleteWithinDeclaredScope,
        )
    ));
    observed.join("|")
}

pub(super) fn root_basename_preserves_contiguous_boundary_and_namespace_prefix() -> String {
    let mut observed: Vec<String> = Vec::new();
    for source in [
        "/boundary/namespace/pkg.root/sub.name/__init__.py",
        "/boundary/namespace/pkg.root/sub.name/__main__.py",
        "/boundary/namespace/pkg.root/sub.name/worker.pyi",
        "/boundary/namespace/pkg.root/sub.name/migrations/0001_initial.py",
    ] {
        let markers = Markers(BTreeMap::from([
            (
                "/boundary/namespace/pkg.root/sub.name/migrations/__init__.py".into(),
                true,
            ),
            (
                "/boundary/namespace/pkg.root/sub.name/__init__.py".into(),
                true,
            ),
            ("/boundary/namespace/pkg.root/__init__.py".into(), true),
            ("/boundary/namespace/__init__.py".into(), false),
        ]));
        match ModuleContextService::new(crate::fixtures::contract::QuietKit).disk(
            Path::new("/boundary"),
            Path::new(source),
            &markers,
        ) {
            ModuleDecision::Known(Some(module)) => {
                observed.push(format!("{:?}", module.package_root_name.0));
                observed.push(format!(
                    "{}",
                    module.path.0.starts_with("pkg.root.sub.name.")
                ));
                observed.push(format!("{}", !module.path.0.contains("namespace")));
            }
            other @ (ModuleDecision::Known(None)
            | ModuleDecision::Need(_)
            | ModuleDecision::Unknown) => observed.push(format!("{other:?}")),
        }
    }
    observed.join("|")
}

pub(super) fn the_filesystem_root_is_joined_without_a_doubled_separator() -> String {
    let markers = Markers::default();
    slashed(
        &ModuleContextService::new(crate::fixtures::contract::QuietKit).disk(
            Path::new("/"),
            Path::new("/mod.py"),
            &markers,
        ),
    )
}

/// A decision's text with its separators written `/`, so one expected row holds on every platform.
fn slashed(decision: &ModuleDecision) -> String {
    format!("{decision:?}").replace("\\\\", "/")
}

/// Windows verbatim paths do not read `/` as a separator, so a marker is the directory joined natively.
pub(super) fn verbatim_markers_are_joined_with_the_native_separator() -> String {
    let mut observed: Vec<String> = Vec::new();
    for directory in [
        Path::new(r"\\?\C:\repo\pkg"),
        Path::new(r"\\?\UNC\server\share\pkg"),
    ] {
        let source = directory.join("mod.py");
        let decision = ModuleContextService::new(crate::fixtures::contract::QuietKit).disk(
            directory,
            &source,
            &Markers::default(),
        );
        observed.push(format!(
            "marker_is_native_join={}",
            decision == ModuleDecision::Need(directory.join("__init__.py"))
        ));
    }
    observed.join("|")
}

/// Disk mode never walks above `root` even when `<root>/__init__.py` exists, matching Given mode.
pub(super) fn disk_stops_at_repository_root_when_root_has_init_py() -> String {
    let root = Path::new("/outer/repo");
    let source = Path::new("/outer/repo/pkg/mod.py");
    let markers = Markers(BTreeMap::from([
        ("/outer/repo/pkg/__init__.py".into(), true),
        ("/outer/repo/__init__.py".into(), true),
    ]));
    format!(
        "disk:{:?}",
        ModuleContextService::new(crate::fixtures::contract::QuietKit).disk(root, source, &markers)
    )
}

/// Given mode with `Partial` inventory returns `Unknown` (never `Known(None)`) for unlisted markers.
pub(super) fn given_partial_inventory_returns_unknown_for_unlisted_marker() -> String {
    let files = BTreeSet::from([PathBuf::from("pkg/mod.py")]);
    format!(
        "partial:{:?}",
        ModuleContextService::new(crate::fixtures::contract::QuietKit).given(
            Path::new("pkg/mod.py"),
            &files,
            ProjectInventoryCompleteness::Partial,
        )
    )
}
