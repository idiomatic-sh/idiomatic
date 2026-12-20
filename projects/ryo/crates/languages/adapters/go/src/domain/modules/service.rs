//! Implementation of `Modules`: repository module/workspace resolution.

use super::constants::{
    ABOVE, CAUSE_SEPARATOR, EMPTY, HERE, JOINER, MODULE_FILE, ROOT, SEPARATOR, WORKSPACE_FILE,
};
use super::interface::ModulesServicePort;
use super::types::{
    Cause, Diagnosed, Directory, FilePlacement, GoModules, Manifest, ManifestDiagnoses,
    ManifestList, ManifestPath, ManifestRefusals, Manifestness, Part, Relative, Replacement,
    Replacing, ResolvedDirectory, Wired, Wiring, WorkspaceMembership,
};
use ryo_language::DependencyOrigin;
use ryo_language::FileId;
use ryo_language::Instruments;
use ryo_language::PointName;
use ryo_language::author::types::FilePath;
/// Module assembly with the registration's recording policy.
#[derive(Clone, Debug)]
pub(super) struct ModulesService<I> {
    /// Instrumentation for project requests.
    instruments: I,
}
impl<I: Instruments> ModulesService<I> {
    /// Bind the project recorder.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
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

/// The module whose manifest is in `directory`.
fn module_in<'a>(modules: &'a GoModules, directory: Directory<'_>) -> Option<&'a Manifest> {
    modules
        .manifests
        .iter()
        .find(|each| each.declared.module.is_some() && Directory::from(&each.manifest) == directory)
}

impl From<&FilePath> for Manifestness {
    fn from(path: &FilePath) -> Self {
        match path.as_ref().rsplit(SEPARATOR).next() {
            Some(MODULE_FILE) => Manifestness::Module,
            Some(WORKSPACE_FILE) => Manifestness::Workspace,
            Some(_) | None => Manifestness::Other,
        }
    }
}
impl<'a> From<&'a ManifestPath> for Directory<'a> {
    fn from(manifest: &'a ManifestPath) -> Self {
        Directory(
            manifest
                .0
                .rsplit_once(SEPARATOR)
                .map_or(ROOT, |(directory, _)| directory),
        )
    }
}
/// Resolve local paths without crossing the repository root.
impl<'a, 'b> From<(Directory<'a>, Relative<'b>)> for ResolvedDirectory {
    fn from((from, relative): (Directory<'a>, Relative<'b>)) -> Self {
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
                    if parts.pop().is_none() {
                        return ResolvedDirectory(None);
                    }
                }
                other => parts.push(Part(other)),
            }
        }
        ResolvedDirectory(Some(
            parts
                .iter()
                .map(|part| part.0)
                .collect::<Vec<&str>>()
                .join(JOINER),
        ))
    }
}
/// Locate a manifest in the request's file order.
fn file_of(files: &[FilePath], manifest: &ManifestPath) -> Option<FileId> {
    let place = files
        .iter()
        .position(|file| file.as_ref() == &*manifest.0)?;
    ryo_language::Count::from(place)
        .checked_fit::<u32>()
        .map(FileId::from)
}

impl From<(&[FilePath], &GoModules)> for ManifestDiagnoses {
    fn from((files, modules): (&[FilePath], &GoModules)) -> Self {
        ManifestDiagnoses(
            modules
                .refused
                .iter()
                .filter_map(|refusal| {
                    file_of(files, &refusal.manifest).map(|file| Diagnosed {
                        file,
                        manifest: Manifestness::from(&FilePath::from(
                            refusal.manifest.0.as_ref().to_owned(),
                        )),
                        reason: refusal.reason.clone(),
                    })
                })
                .collect(),
        )
    }
}
impl From<(&[FilePath], &GoModules)> for Wired<Wiring> {
    fn from((files, modules): (&[FilePath], &GoModules)) -> Self {
        let mut rows = Vec::new();
        for manifest in modules
            .manifests
            .iter()
            .filter(|each| each.declared.module.is_some())
        {
            let Some(source) = file_of(files, &manifest.manifest) else {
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
                        ResolvedDirectory::from((
                            Directory::from(&manifest.manifest),
                            Relative(&each.to.0),
                        ))
                        .0
                    })
                    .and_then(|directory| module_in(modules, Directory(&directory)));
                let named = modules.manifests.iter().find(|each| {
                    each.declared.module.as_ref() == Some(&requirement.path)
                        && each.manifest != manifest.manifest
                });
                let found = if local.is_some() { replaced } else { named };
                let target = match found {
                    Some(target) => match file_of(files, &target.manifest) {
                        Some(target) => target,
                        None => continue,
                    },
                    None => FileId::NO_FILE,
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
}
impl From<Option<&Replacement>> for Replacing {
    fn from(replacement: Option<&Replacement>) -> Self {
        Replacing(replacement.map_or_else(String::new, |each| {
            if each.to_version.0.is_empty() {
                each.to.0.to_string()
            } else {
                format!("{} {}", each.to.0, each.to_version.0)
            }
        }))
    }
}
impl From<(&[FilePath], &GoModules)> for Wired<WorkspaceMembership> {
    fn from((files, modules): (&[FilePath], &GoModules)) -> Self {
        let mut rows = Vec::new();
        for workspace in modules
            .manifests
            .iter()
            .filter(|each| each.declared.module.is_none())
        {
            for used in &workspace.declared.uses {
                if let Some(member) = ResolvedDirectory::from((
                    Directory::from(&workspace.manifest),
                    Relative(&used.0),
                ))
                .0
                .and_then(|directory| module_in(modules, Directory(&directory)))
                    && let (Some(workspace), Some(module)) = (
                        file_of(files, &workspace.manifest),
                        file_of(files, &member.manifest),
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
}
impl From<(&[FilePath], &GoModules)> for Wired<FilePlacement> {
    fn from((files, modules): (&[FilePath], &GoModules)) -> Self {
        let mut rows = Vec::new();
        for (place, file) in files.iter().enumerate() {
            let path = ManifestPath(file.as_ref().into());
            let mut directory = Directory::from(&path);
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
                && let Some(manifest) = file_of(files, &module.manifest)
            {
                rows.push(FilePlacement {
                    path: FileId::from(ryo_language::Count::from(place).ordinal()),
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

impl<I: Instruments> ModulesServicePort for ModulesService<I> {
    fn manifestness_of(&self, path: &FilePath) -> Manifestness {
        Manifestness::from(path)
    }
    fn directory_of<'a>(&self, manifest: &'a ManifestPath) -> Directory<'a> {
        Directory::from(manifest)
    }

    fn assemble(&self, mut manifests: ManifestList, mut refused: ManifestRefusals) -> GoModules {
        let start = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(ModuleAssembler.assemble)
        )));
        refused.sort_by(|left, right| left.manifest.cmp(&right.manifest));
        manifests.sort_by(|left, right| left.manifest.cmp(&right.manifest));
        let modules = GoModules {
            manifests: manifests.0,
            refused: refused.0,
        };
        self.instruments.leave(start, &[]);
        modules
    }
}
