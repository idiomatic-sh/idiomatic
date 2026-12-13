//! Module identity preserves raw package directories and strips only the source extension.
use super::constants;
use super::interface::ModuleContext;
use super::types::{
    Basenames, Markers, ModuleDecision, ModuleDottedPath, PackageModule, PackageRootName,
};
use ryo_language::{NameText, ProjectInventoryCompleteness};
use std::{
    collections::BTreeSet,
    path::{Component, Path, PathBuf},
};

/// Locate modules in a supplied inventory or from observed disk markers.
#[derive(Clone, Debug)]
pub(crate) struct ModuleContextService<I> {
    /// Provider recorder for inventory traversal.
    instruments: I,
}
impl<I: ryo_language::Instruments> ModuleContextService<I> {
    /// Bind ancestry searches to the selected project recorder.
    #[must_use = "returns the bound ancestry policy"]
    pub(crate) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
    /// Derive a dotted identity only within a fully observed package ancestry.
    fn module_path(&self, file: &Path, package: Option<&Path>) -> ModuleDecision {
        let Some(package) = package else {
            return ModuleDecision::Known(None);
        };
        let Some(parent) = package.parent() else {
            return ModuleDecision::Unknown;
        };
        let Ok(relative) = file.strip_prefix(parent) else {
            return ModuleDecision::Unknown;
        };
        let mut parts = Vec::new();
        for component in relative.parent().into_iter().flat_map(Path::components) {
            let Component::Normal(component) = component else {
                return ModuleDecision::Unknown;
            };
            let Some(directory) = component.to_str() else {
                return ModuleDecision::Unknown;
            };
            parts.push(directory);
        }
        let Some(names) = self.basenames(file) else {
            return ModuleDecision::Unknown;
        };
        parts.push(<&str>::from(names.module));
        let Some(root_name) = package.file_name().and_then(|name| name.to_str()) else {
            return ModuleDecision::Unknown;
        };
        ModuleDecision::Known(Some(PackageModule {
            path: ModuleDottedPath(parts.join(constants::DOT)),
            package_root_name: PackageRootName(root_name.to_owned()),
        }))
    }
}
impl<I: ryo_language::Instruments> ModuleContext for ModuleContextService<I> {
    fn basenames<'a>(&self, file: &'a Path) -> Option<Basenames<'a>> {
        let name = file.file_name()?.to_str()?;
        let module = name
            .strip_suffix(constants::STUB_SUFFIX)
            .or_else(|| name.strip_suffix(constants::MODULE_SUFFIX))?;
        let package = file.parent()?.file_name()?.to_str()?;
        Some(Basenames {
            module: NameText::from(module),
            package: NameText::from(package),
        })
    }

    fn disk(&self, root: &Path, file: &Path, markers: &Markers) -> ModuleDecision {
        let Some(mut directory) = file.parent() else {
            return ModuleDecision::Unknown;
        };
        if !directory.starts_with(root) {
            return ModuleDecision::Unknown;
        }
        let mut package = None;
        loop {
            let marker = directory.join(constants::INIT_FILE);
            match markers.0.get(&marker) {
                None => return ModuleDecision::Need(marker),
                Some(false) => return self.module_path(file, package),
                Some(true) => {
                    if directory == root {
                        return ModuleDecision::Unknown;
                    }
                    package = Some(directory);
                }
            }
            if directory == root {
                return ModuleDecision::Unknown;
            }
            let Some(parent) = directory.parent() else {
                return ModuleDecision::Unknown;
            };
            directory = parent;
        }
    }

    fn relative_to(&self, root: &Path, path: &Path) -> Option<PathBuf> {
        let root: Vec<_> = root.components().collect();
        let path: Vec<_> = path.components().collect();
        if !matches!(
            root.first(),
            Some(Component::RootDir | Component::Prefix(_))
        ) || root.first() != path.first()
        {
            return None;
        }
        let common = root
            .iter()
            .zip(&path)
            .take_while(|(left, right)| left == right)
            .count();
        let ups = (common..root.len()).map(|_| Path::new(constants::PARENT_DIRECTORY).as_os_str());
        let downs = path.iter().skip(common).map(|part| part.as_os_str());
        let mut result = PathBuf::new().into_os_string();
        for (index, part) in ups.chain(downs).enumerate() {
            if index > 0 {
                result.push(constants::SEPARATOR);
            }
            result.push(part);
        }
        Some(PathBuf::from(result))
    }
}

impl<I: ryo_language::Instruments> super::interface::InventoryContext for ModuleContextService<I> {
    fn given(
        &self,
        file: &Path,
        files: &BTreeSet<PathBuf>,
        completeness: ProjectInventoryCompleteness,
    ) -> ModuleDecision {
        self.instruments.measure(
            ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(InventoryResolver.given)
            )),
            || {
                let Some(mut directory) = file.parent() else {
                    return ModuleDecision::Unknown;
                };
                let mut package = None;
                loop {
                    if !files.contains(&directory.join(constants::INIT_FILE)) {
                        return match completeness {
                            ProjectInventoryCompleteness::CompleteWithinDeclaredScope => {
                                self.module_path(file, package)
                            }
                            ProjectInventoryCompleteness::Partial => ModuleDecision::Unknown,
                        };
                    }
                    if directory.as_os_str().is_empty() {
                        return ModuleDecision::Unknown;
                    }
                    package = Some(directory);
                    let Some(parent) = directory.parent() else {
                        return ModuleDecision::Unknown;
                    };
                    directory = parent;
                }
            },
        )
    }
}
