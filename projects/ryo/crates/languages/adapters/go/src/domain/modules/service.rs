//! Implementation of `Modules`: repository module/workspace resolution and `go.mod` tree reading.

use crate::domain::syntax::interface::ReadSyntax as _;
use std::borrow::Cow;

use super::constants::{
    ABOVE, CAUSE_SEPARATOR, EMPTY, HERE, JOINER, MODULE_FILE, QUOTES, REQUIRE_VERB, ROOT,
    SEPARATOR, WORKSPACE_FILE,
};
use super::interface::{ModuleProjection, Modules};
use super::types::{
    Cause, Diagnosed, Directory, FilePlacement, GoModules, Located, Manifest, ManifestPath,
    ManifestRefusal, Manifestness, ModuleMapping, Part, Relative, Replacement, Replacing,
    RequiredLine, Verb, Wired, Wiring, WorkspaceMembership,
};
use crate::domain::extras::types::Extra;
use crate::domain::file_view::types::WalkedTree;
use crate::domain::literals::interface::Literals;
use crate::domain::literals::types::{Unquoted, Written as LiteralText};

use crate::domain::syntax::types::Kind;
use ryo_language::{DependencyOrigin, FileId, FilePath, Integer, MappingKind, NO_FILE, Position};

/// Provider-bound Modules operations.
#[derive(Clone, Debug)]
pub(crate) struct ModulesService<I, L> {
    /// Selected instruments for this provider.
    instruments: I,
    /// Selected literals for this provider.
    literals: L,
}

impl<I: ryo_language::Instruments, L: Literals> ModulesService<I, L> {
    /// Bind the worker instruments and readers at provider construction.
    pub(crate) const fn new(instruments: I, literals: L) -> Self {
        Self {
            instruments,
            literals,
        }
    }

    /// Whether the `go.mod` element at `at` starts with the verb that requires a module.
    fn verb_of(&self, tree: &WalkedTree<'_, impl ryo_language::Instruments>, at: Position) -> Verb {
        if words(tree, at)
            .next()
            .is_some_and(|verb| self.word_text(tree, verb).0 == REQUIRE_VERB)
        {
            Verb::Require
        } else {
            Verb::Other
        }
    }
}

/// The directory above `directory`; the root's is the root.
fn above(directory: Directory<'_>) -> Directory<'_> {
    Directory(
        directory
            .0
            .rsplit_once(SEPARATOR)
            .map_or(ROOT, |(parent, _)| parent),
    )
}

/// Why the relation is read in part for each manifest the tool refused.
fn causes_of(modules: &GoModules) -> Vec<Cause> {
    modules
        .refused
        .iter()
        .map(|refusal| {
            Cause(
                format!(
                    "{}{CAUSE_SEPARATOR}{}",
                    refusal.manifest.0, refusal.reason.0
                )
                .into(),
            )
        })
        .collect()
}

/// The words of the `go.mod` element at `at`, in order: its children that are words.
fn words<'a>(
    tree: &'a WalkedTree<'_, impl ryo_language::Instruments>,
    at: Position,
) -> impl Iterator<Item = Position> + 'a {
    tree.children(at)
        .filter(move |each| tree.kind(*each) == Kind::Extra(Extra::ModWord))
}

impl<I: ryo_language::Instruments, L: Literals> Modules for ModulesService<I, L> {
    fn manifestness_of(&self, path: &FilePath) -> Manifestness {
        manifestness_of(path)
    }
    fn directory_of<'a>(&self, manifest: &'a ManifestPath) -> Directory<'a> {
        directory_of(manifest)
    }
    fn word_text<'a>(
        &self,
        tree: &WalkedTree<'a, impl ryo_language::Instruments>,
        at: Position,
    ) -> Unquoted<'a> {
        let spelled = tree.written(at).0;
        if spelled.starts_with(QUOTES) {
            self.literals
                .unquoted(LiteralText(spelled))
                .unwrap_or(Unquoted(Cow::Borrowed(spelled)))
        } else {
            Unquoted(Cow::Borrowed(spelled))
        }
    }

    fn required_at(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Option<RequiredLine> {
        if tree.kind(at) != Kind::Extra(Extra::ModLine) {
            return None;
        }
        let owner = tree.parent(at);
        let in_block = tree.kind(owner) == Kind::Extra(Extra::ModLineBlock);
        if in_block && self.verb_of(tree, owner) != Verb::Require {
            return None;
        }
        if !in_block && self.verb_of(tree, at) != Verb::Require {
            return None;
        }
        let skipped = usize::from(!in_block);
        let mut written_words = words(tree, at).skip(skipped);
        let path = written_words.next()?;
        let version = written_words.next();
        let earlier = tree
            .children(owner)
            .take_while(|each| *each != at)
            .filter(|each| {
                tree.kind(*each) == Kind::Extra(Extra::ModLine)
                    && (in_block || self.verb_of(tree, *each) == Verb::Require)
            })
            .count();
        Some(RequiredLine {
            path,
            version,
            owner,
            ordinal: Integer::from(i64::try_from(earlier).unwrap_or(i64::MAX)),
        })
    }

    fn mapping_of(
        &self,
        tree: &WalkedTree<'_, impl ryo_language::Instruments>,
        at: Position,
    ) -> Option<ModuleMapping> {
        let found = tree.kind(at);
        if found == Kind::Extra(Extra::ModFile) {
            Some(ModuleMapping {
                kind: MappingKind::Implicit,
                owner: at,
            })
        } else if found == Kind::Extra(Extra::ModLineBlock)
            && self.verb_of(tree, at) == Verb::Require
        {
            Some(ModuleMapping {
                kind: MappingKind::Standard,
                owner: tree.parent(at),
            })
        } else {
            None
        }
    }

    fn assemble(
        &self,
        mut manifests: Vec<Manifest>,
        mut refused: Vec<ManifestRefusal>,
    ) -> GoModules {
        let start = self
            .instruments
            .enter(ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(ModuleAssembler.assemble)
            )));
        refused.sort_by(|left, right| left.manifest.cmp(&right.manifest));
        manifests.sort_by(|left, right| left.manifest.cmp(&right.manifest));
        let modules = GoModules { manifests, refused };
        self.instruments.leave(start, &[]);
        modules
    }
}

/// Classify a manifest by basename.
fn manifestness_of(path: &FilePath) -> Manifestness {
    match path.as_ref().rsplit(SEPARATOR).next() {
        Some(MODULE_FILE) => Manifestness::Module,
        Some(WORKSPACE_FILE) => Manifestness::Workspace,
        Some(_) | None => Manifestness::Other,
    }
}

/// Containing directory of a manifest.
fn directory_of(manifest: &ManifestPath) -> Directory<'_> {
    Directory(
        manifest
            .0
            .rsplit_once(SEPARATOR)
            .map_or(ROOT, |(directory, _)| directory),
    )
}

/// The module whose manifest is in `directory`.
fn module_in<'a>(modules: &'a GoModules, directory: Directory<'_>) -> Option<&'a Manifest> {
    modules
        .manifests
        .iter()
        .find(|each| each.declared.module.is_some() && directory_of(&each.manifest) == directory)
}

/// Project module rows on demand from the assembled workspace.
#[derive(Clone, Copy, Debug)]
pub(crate) struct GoModuleProjection;

impl ModuleProjection for GoModuleProjection {
    fn resolve(&self, from: Directory<'_>, relative: Relative<'_>) -> Option<Located> {
        let mut parts: Vec<Part<'_>> = from
            .0
            .split(SEPARATOR)
            .filter(|part| !part.is_empty())
            .map(Part)
            .collect();
        for part in relative.0.split(SEPARATOR) {
            match part {
                EMPTY | HERE => {}
                ABOVE => {
                    let _: Part<'_> = parts.pop()?;
                }
                other => parts.push(Part(other)),
            }
        }
        Some(Located(
            parts
                .iter()
                .map(|part| part.0)
                .collect::<Vec<&str>>()
                .join(JOINER),
        ))
    }

    fn file_of(&self, files: &[FilePath], manifest: &ManifestPath) -> Option<FileId> {
        files
            .iter()
            .position(|file| file.as_ref() == &*manifest.0)
            .map(|place| FileId::from(u32::try_from(place).unwrap_or(u32::MAX)))
    }

    fn diagnoses_in(&self, modules: &GoModules, files: &[FilePath]) -> Vec<Diagnosed> {
        modules
            .refused
            .iter()
            .filter_map(|refusal| {
                self.file_of(files, &refusal.manifest)
                    .map(|file| Diagnosed {
                        file,
                        manifest: manifestness_of(&FilePath::from(
                            refusal.manifest.0.as_ref().to_owned(),
                        )),
                        reason: refusal.reason.clone(),
                    })
            })
            .collect()
    }

    fn wirings_in(&self, modules: &GoModules, files: &[FilePath]) -> Wired<Wiring> {
        let mut rows = Vec::new();
        for manifest in modules
            .manifests
            .iter()
            .filter(|each| each.declared.module.is_some())
        {
            let Some(source) = self.file_of(files, &manifest.manifest) else {
                continue;
            };
            for requirement in &manifest.declared.requirements {
                let of_module = |each: &&Replacement| each.from == requirement.path;
                let replacement = manifest
                    .declared
                    .replacements
                    .iter()
                    .filter(of_module)
                    .find(|each| !each.version.0.is_empty() && each.version == requirement.version)
                    .or_else(|| {
                        manifest
                            .declared
                            .replacements
                            .iter()
                            .filter(of_module)
                            .find(|each| each.version.0.is_empty())
                    });
                let local = replacement.filter(|each| each.to.0.starts_with('.'));
                let replaced = local
                    .and_then(|each| {
                        self.resolve(directory_of(&manifest.manifest), Relative(&each.to.0))
                    })
                    .and_then(|directory| module_in(modules, Directory(&directory.0)));
                let named = modules.manifests.iter().find(|each| {
                    each.declared.module.as_ref() == Some(&requirement.path)
                        && each.manifest != manifest.manifest
                });
                let found = if local.is_some() { replaced } else { named };
                let target = match found {
                    Some(target) => match self.file_of(files, &target.manifest) {
                        Some(target) => target,
                        None => continue,
                    },
                    None => NO_FILE,
                };
                rows.push(Wiring {
                    source,
                    target,
                    origin: if local.is_some() {
                        DependencyOrigin::Path
                    } else {
                        DependencyOrigin::Registry
                    },
                    path: requirement.path.clone(),
                    version: requirement.version.clone(),
                    replacement: replacement.cloned(),
                });
            }
        }
        Wired {
            rows,
            refused: causes_of(modules),
        }
    }

    fn replacement_text(&self, replacement: Option<&Replacement>) -> Replacing {
        Replacing(replacement.map_or_else(String::new, |each| {
            if each.to_version.0.is_empty() {
                each.to.0.to_string()
            } else {
                format!("{} {}", each.to.0, each.to_version.0)
            }
        }))
    }

    fn holdings_in(&self, modules: &GoModules, files: &[FilePath]) -> Wired<WorkspaceMembership> {
        let mut rows = Vec::new();
        for workspace in modules
            .manifests
            .iter()
            .filter(|each| each.declared.module.is_none())
        {
            for used in &workspace.declared.uses {
                if let Some(member) = self
                    .resolve(directory_of(&workspace.manifest), Relative(&used.0))
                    .and_then(|directory| module_in(modules, Directory(&directory.0)))
                    && let (Some(workspace), Some(module)) = (
                        self.file_of(files, &workspace.manifest),
                        self.file_of(files, &member.manifest),
                    )
                {
                    rows.push(WorkspaceMembership { workspace, module });
                }
            }
        }
        Wired {
            rows,
            refused: causes_of(modules),
        }
    }

    fn placed_in(&self, modules: &GoModules, files: &[FilePath]) -> Wired<FilePlacement> {
        let mut rows = Vec::new();
        for (place, file) in files.iter().enumerate() {
            let path = ManifestPath(file.as_ref().into());
            let mut directory = directory_of(&path);
            let owner = loop {
                if let Some(module) = module_in(modules, directory) {
                    break Some(module);
                }
                if directory.0.is_empty() {
                    break None;
                }
                directory = above(directory);
            };
            if let Some(module) = owner
                && let Some(manifest) = self.file_of(files, &module.manifest)
            {
                rows.push(FilePlacement {
                    path: FileId::from(u32::try_from(place).unwrap_or(u32::MAX)),
                    module: manifest,
                });
            }
        }
        Wired {
            rows,
            refused: causes_of(modules),
        }
    }
}
