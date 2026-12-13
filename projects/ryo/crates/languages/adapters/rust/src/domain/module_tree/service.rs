//! Draw each crate’s module tree and resolve written paths against it.

use super::constants::{
    CRATE, DIRECTORY_OWNER, GLOB, MACRO_CRATE, MODULE_SEPARATOR, SELF, SELF_TYPE, SOURCE, SUPER,
};
use super::types::{
    Body, Exposure, ModDeclaration, ModuleFacts, ModulePath, ModuleSegment, ModuleText, ModuleTree,
    Placing, SourceCount, TestGate, Unfollowed,
};
use super::types::{ModuleLocation, TreeBuilder};
use crate::domain::paths::interface::Paths;

use crate::domain::paths::types::RepoPath;
use crate::domain::paths::types::Section;
use crate::domain::paths::types::{Ownership, Relative};
use std::collections::{BTreeMap, BTreeSet};

/// The files declaring `module` in the tree.
fn files_for<'a>(tree: &'a ModuleTree, module: &[ModuleSegment]) -> &'a [RepoPath] {
    tree.modules.get(module).map_or(&[], Vec::as_slice)
}

/// The files that own the longest module prefix of `written`, seen from `module`. Paths that start outside the crate
/// (external crates, the prelude, `Self`) resolve to nothing; the compiler owns whether they are valid. Several files own one
/// prefix when the module is declared under alternate `#[cfg]`s.
#[must_use = "discarding the returned value drops computed data"]
fn resolve<'a>(
    tree: &'a ModuleTree,
    module: &[ModuleSegment],
    written: &[ModuleSegment],
) -> Option<&'a [RepoPath]> {
    let mut segments = written.iter();
    let mut base: Vec<ModuleSegment> = match &**segments.next()? {
        CRATE => Vec::new(),
        SELF => module.to_vec(),
        SUPER => module.split_last()?.1.to_vec(),
        MACRO_CRATE | SELF_TYPE => return None,
        first => {
            let mut child = Vec::with_capacity(module.len() + 1);
            child.extend_from_slice(module);
            child.push(ModuleSegment(first.into()));
            if !tree.modules.contains_key(child.as_slice()) {
                return None;
            }
            // A child module named bare: the first segment is part of the target.
            segments = written.iter();
            module.to_vec()
        }
    };
    for segment in segments {
        match &**segment {
            SUPER => base.truncate(base.len().checked_sub(1)?),
            GLOB | SELF => {}
            _ => base.push(segment.clone()),
        }
    }
    // The module, then each module above it up to the crate root, the nearest first.
    std::iter::successors(Some(base.as_slice()), |prefix| {
        prefix.split_last().map(|(_, rest)| rest)
    })
    .map(|prefix| files_for(tree, prefix))
    .find(|files| !files.is_empty())
}

/// The leading segments of `written`, a path from the crate root of `tree`, another crate may name: it names a module only through
/// modules declared `pub`, so at the first that is not, the path names an item of the module above it (`use dependency::name` names
/// the `pub fn name` of the root when its `mod name` is private).
#[must_use = "discarding the returned value drops computed data"]
fn exported<'w>(tree: &ModuleTree, written: &'w [ModuleSegment]) -> &'w [ModuleSegment] {
    let mut module = Vec::with_capacity(written.len());
    let reachable = written
        .iter()
        .take_while(|segment| {
            module.push((*segment).clone());
            !tree.unexported.contains(module.as_slice())
        })
        .count();
    written.get(..reachable).unwrap_or(written)
}

/// Declares the module `module` in `file`.
fn declare(tree: &mut ModuleTree, module: ModulePath, file: &RepoPath) {
    tree.files
        .entry(file.clone())
        .or_default()
        .push(module.clone());
    tree.modules.entry(module).or_default().push(file.clone());
}

/// A module path as it is read in a finding: its segments joined with `::`.
fn module_text(module: &ModulePath) -> ModuleText {
    ModuleText(
        module
            .iter()
            .map(|segment| &**segment)
            .collect::<Vec<_>>()
            .join(MODULE_SEPARATOR)
            .into(),
    )
}

/// Stateless service implementing `ModuleTree`.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct ModuleTreeService;

impl super::interface::ModuleTree for ModuleTreeService {
    type Builder<I: ryo_language::Instruments, P: Paths> = TreeBuilder<I, P>;
    fn resolve<'a>(
        &self,
        tree: &'a ModuleTree,
        module: &[ModuleSegment],
        written: &[ModuleSegment],
    ) -> Option<&'a [RepoPath]> {
        resolve(tree, module, written)
    }

    fn exported<'w>(&self, tree: &ModuleTree, written: &'w [ModuleSegment]) -> &'w [ModuleSegment] {
        exported(tree, written)
    }
}

impl<I: ryo_language::Instruments, P: Paths> super::interface::BuildTree for TreeBuilder<I, P> {
    type Paths = P;
    type Instruments = I;
    /// Bind the project worker's path conventions and instrumentation.
    fn new(paths: P, instruments: I) -> Self {
        Self { paths, instruments }
    }

    /// What a file declares, as the module it declares and where that module's own children and `#[path]` are relative to, given
    /// the module the file is and the directory its children resolve under.
    fn placed(
        &self,
        declared: &ModDeclaration,
        file: &RepoPath,
        module: &[ModuleSegment],
        base: &RepoPath,
    ) -> Placing {
        let (mut base, mut path_base) = (Some(base.clone()), Some(self.paths.directory_of(file)));
        let mut child = module.to_vec();
        for step in &declared.around {
            let inline = match &step.path {
                Section::Present(explicit) => path_base
                    .as_ref()
                    .and_then(|dir| self.paths.lexical_join(dir, &Relative(explicit.0.clone()))),
                Section::Absent => base
                    .as_ref()
                    .and_then(|dir| self.paths.lexical_join(dir, &Relative(step.name.0.clone()))),
            };
            base.clone_from(&inline);
            path_base = inline;
            child.push(step.name.clone());
        }
        child.push(declared.name.clone());
        Placing {
            module: ModulePath(child),
            base,
            path_base,
        }
    }

    /// The tree of the crate rooted at `root`, of the package in `package`, its module files found among `files`.
    fn draw<'f>(
        &self,
        files: &BTreeSet<RepoPath>,
        package: &RepoPath,
        root: &RepoPath,
        facts_of: &(impl Fn(&RepoPath) -> Option<&'f ModuleFacts> + Sync),
    ) -> ModuleTree {
        let mut drawn = ModuleTree {
            package: package.clone(),
            modules: BTreeMap::new(),
            files: BTreeMap::new(),
            gaps: Vec::new(),
            tests: BTreeSet::new(),
            unexported: BTreeSet::new(),
        };
        declare(&mut drawn, ModulePath::default(), root);
        let mut active = vec![root.clone()];
        self.visit(
            files,
            &mut drawn,
            &mut active,
            root,
            ModuleLocation {
                module: &[],
                base: &self.paths.directory_of(root),
            },
            facts_of,
        );
        drawn
    }

    /// Follows every module `file` declares as module `module`, its children resolving under `base`. `active` is the chain of files
    /// being visited: a file declaring itself, directly or through `#[path]`, is a cycle; a file placed twice under different modules is not.
    fn visit<'f>(
        &self,
        files: &BTreeSet<RepoPath>,
        tree: &mut ModuleTree,
        active: &mut Vec<RepoPath>,
        file: &RepoPath,
        ModuleLocation { module, base }: ModuleLocation<'_>,
        facts_of: &(impl Fn(&RepoPath) -> Option<&'f ModuleFacts> + Sync),
    ) {
        let Some(facts) = facts_of(file) else { return };
        for declared in &facts.declared {
            let Placing {
                module: child,
                base: child_base,
                path_base,
            } = self.placed(declared, file, module, base);
            if declared.gate == TestGate::Test {
                tree.tests.extend([child.clone()]);
            }
            if declared.reach == Exposure::Crate {
                tree.unexported.extend([child.clone()]);
            }
            if declared.body == Body::Inline {
                tree.modules.entry(child).or_default().push(file.clone());
                continue;
            }
            let candidates: Vec<RepoPath> = match &declared.path {
                Section::Present(explicit) => path_base
                    .as_ref()
                    .and_then(|dir| self.paths.lexical_join(dir, &Relative(explicit.0.clone())))
                    .into_iter()
                    .collect(),
                Section::Absent => {
                    let sibling = Relative(format!("{}{SOURCE}", declared.name).into());
                    let owner = Relative(format!("{}/{DIRECTORY_OWNER}", declared.name).into());
                    child_base
                        .as_ref()
                        .into_iter()
                        .flat_map(|dir| {
                            [
                                self.paths.lexical_join(dir, &sibling),
                                self.paths.lexical_join(dir, &owner),
                            ]
                        })
                        .flatten()
                        .collect()
                }
            };
            let present: Vec<RepoPath> = candidates
                .into_iter()
                .filter(|candidate| files.contains(candidate))
                .collect();
            // A module with no file, or with two, is not followed.
            let [target] = present.as_slice() else {
                tree.gaps.push(Unfollowed::Files {
                    file: file.clone(),
                    module: module_text(&child),
                    count: if present.is_empty() {
                        SourceCount::None
                    } else {
                        SourceCount::Two
                    },
                });
                continue;
            };
            declare(tree, child.clone(), target);
            if active.contains(target) {
                tree.gaps.push(Unfollowed::Loading {
                    file: file.clone(),
                    module: module_text(&child),
                    target: target.clone(),
                });
                continue;
            }
            // A file loaded through `#[path]` or `mod.rs` owns its directory; `x.rs` owns `x/`.
            let next_base = if matches!(declared.path, Section::Present(_))
                || self.paths.owns_directory(target) == Ownership::Owns
            {
                self.paths.directory_of(target)
            } else {
                self.paths
                    .lexical_join(
                        &self.paths.directory_of(target),
                        &Relative(self.paths.stem(target).0),
                    )
                    .unwrap_or_else(|| self.paths.directory_of(target))
            };
            let depth = active.len();
            active.push(target.clone());
            self.visit(
                files,
                tree,
                active,
                target,
                ModuleLocation {
                    module: &child,
                    base: &next_base,
                },
                facts_of,
            );
            active.truncate(depth);
        }
    }
    fn tree<'f>(
        &self,
        files: &BTreeSet<RepoPath>,
        package: &RepoPath,
        root: &RepoPath,
        facts_of: &(impl Fn(&RepoPath) -> Option<&'f ModuleFacts> + Sync),
    ) -> ModuleTree {
        let mark = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(TreeBuilder.tree)
            )));
        let answer = self.draw(files, package, root, facts_of);
        self.instruments.leave(mark, &[]);
        answer
    }
}
