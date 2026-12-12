//! The `check` fixture's workspace loaded over a tree through the manifest adapter, placed, and the matching adapter's
//! compiles: what the check's cases of the concepts that plan the lint call build their subjects from.

use std::collections::BTreeMap;
use std::sync::Arc;

use super::{PACKAGE, RULE, SPEC, TEMPLATE, WORKSPACE};
use crate::domain::loading::service::{begin, finish, next, rule_read, spec_read, template_read};
use crate::outbound::manifest::interface::ManifestPort as _;
use crate::outbound::manifest::types::DefinitionText;
use crate::outbound::matching::interface::MatchingPort as _;
use tastemaker_values::domain::applications::types::{Carried, Compilers, ParamSet};
use tastemaker_values::domain::definitions::types::{LoadedWorkspace, Role};
use tastemaker_values::domain::entries::service::rule_release;
use tastemaker_values::domain::packages::types::{
    PackageName, PackageRoot, Reach, ResolvedPackage, SourcePath,
};
use tastemaker_values::domain::paths::types::RepoPath;
use tastemaker_values::domain::placement::service::place;
use tastemaker_values::domain::placement::types::Placement;
use tastemaker_values::domain::scopes::service::composition_of;
use tastemaker_values::domain::scopes::types::ScopeIndex;
use tastemaker_values::domain::selectors::types::{
    PathSet, PathTest, PatternFailure, SetGlob, Spelling,
};

/// The `check` fixture's workspace over `files`, loaded.
#[must_use]
pub fn workspace(files: &[&str]) -> LoadedWorkspace {
    workspace_of(WORKSPACE, SPEC, files)
}

/// The workspace file `root` over `files`, loaded, each spec it applies read as `spec` and the `check` fixture's rule and
/// template read for every rule and template.
///
/// # Panics
///
/// When a fixture does not read, which it always does.
#[must_use]
#[expect(
    clippy::expect_used,
    clippy::panic,
    reason = "test support: a fixture that does not read is a broken test, and the panic names which"
)]
pub fn workspace_of(root: &str, spec: &str, files: &[&str]) -> LoadedWorkspace {
    let manifest = crate::outbound::manifest::factory::toml();
    let root = manifest
        .workspace_file(&DefinitionText(root.into()))
        .expect("the workspace reads");
    let Role::Root(section) = root.role else {
        panic!("a root file")
    };
    let mut packages = BTreeMap::new();
    drop(
        packages.insert(
            PackageName("p".into()),
            ResolvedPackage {
                directory: PackageRoot("/p".into()),
                pin: tastemaker_values::domain::packages::types::PackageSource::Path(SourcePath(
                    "p".into(),
                )),
                manifest: manifest
                    .package(&DefinitionText(PACKAGE.into()))
                    .expect("the package reads"),
                reach: Reach::Direct,
            },
        ),
    );
    let mut loading = begin(LoadedWorkspace {
        file: RepoPath("tastemaker.toml".into()),
        directory: RepoPath::default(),
        section,
        composition: root.composition,
        locals: Vec::new(),
        packages,
        specs: BTreeMap::new(),
        rules: BTreeMap::new(),
        templates: BTreeMap::new(),
        latest: BTreeMap::new(),
        files: files.iter().map(|file| RepoPath((*file).into())).collect(),
        local_packages: Vec::new(),
    });
    while let Some(wanted) = next(&mut loading) {
        let definition = manifest
            .definition(
                wanted.release.kind,
                &DefinitionText(
                    match wanted.release.kind {
                        tastemaker_values::domain::packages::types::DefinitionKind::Rule => RULE,
                        tastemaker_values::domain::packages::types::DefinitionKind::Spec => spec,
                        tastemaker_values::domain::packages::types::DefinitionKind::Template => {
                            TEMPLATE
                        }
                    }
                    .into(),
                ),
            )
            .expect("the definition reads");
        match definition {
            tastemaker_values::domain::definitions::types::Definition::Rule(rule) => {
                rule_read(&mut loading, &wanted, rule);
            }
            tastemaker_values::domain::definitions::types::Definition::Spec(spec_file) => {
                let problems = spec_read(&mut loading, &wanted, spec_file);
                assert!(
                    problems.is_empty(),
                    "the fixture spec has no variable problems"
                );
            }
            tastemaker_values::domain::definitions::types::Definition::Template(template) => {
                template_read(&mut loading, &wanted, template);
            }
        }
    }
    finish(loading).workspace
}

/// The matching port's compile of one pattern.
fn compile(spelling: &Spelling) -> Result<Arc<dyn PathTest>, PatternFailure> {
    crate::outbound::matching::factory::globset().compile(spelling)
}

/// The matching port's compile of a set of globs.
fn compile_set(globs: &[SetGlob]) -> Result<Arc<dyn PathSet>, PatternFailure> {
    crate::outbound::matching::factory::globset().compile_set(globs)
}

/// The matching port's compiles, as the domain is handed them.
#[must_use]
pub fn matching() -> Compilers<'static> {
    Compilers {
        compile: &compile,
        sets: &compile_set,
    }
}

/// `workspace` placed.
///
/// # Panics
///
/// When the fixture does not place, which it always does.
#[must_use]
#[expect(
    clippy::expect_used,
    reason = "test support: a fixture that does not place is a broken test, and the panic says so"
)]
pub fn placement(workspace: &LoadedWorkspace) -> Placement {
    place(
        workspace,
        matching().compile,
        &crate::outbound::manifest::factory::toml(),
    )
    .expect("the fixture places")
}

/// The marker rule's one application, at the workspace's root, with no params.
///
/// # Panics
///
/// When the fixture's workspace applies no rule at its root, which it always does.
#[must_use]
#[expect(
    clippy::expect_used,
    reason = "test support: the fixture's workspace applies its one rule at its root, and the panic says when it does not"
)]
pub fn applications<'w>(workspace: &'w LoadedWorkspace, placement: &Placement) -> Vec<Carried<'w>> {
    let scope = placement
        .scopes
        .first()
        .expect("the placement has its root scope");
    let entry = composition_of(workspace, &scope.composition)
        .rules
        .first()
        .expect("the root applies the marker rule");
    vec![Carried {
        scope: ScopeIndex(0),
        entry,
        release: rule_release(entry),
        params: ParamSet::default(),
    }]
}
