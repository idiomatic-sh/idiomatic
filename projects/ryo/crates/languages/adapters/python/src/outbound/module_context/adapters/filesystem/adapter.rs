//! Disk package marker observations fed to the pure module context policy.
use super::constants::{
    KNOWN_MODULE_LACKS_SOURCE_PACKAGE_BASENAMES, MODULE_MARKER_CANNOT_BE_EXPRESSED_FROM_RUN_ROOT,
    MODULE_MARKER_PATH_IS_NOT_UTF_8, PATH_SEPARATOR, PYTHON_EXTENSION, STUB_EXTENSION,
    UNRESOLVED_MODULE_CONTEXT_OBSERVATION,
};
use crate::domain::module_context::constants as module_constants;
use crate::domain::module_context::interface::{
    InventoryContextServicePort, ModuleContextServicePort,
};
use crate::domain::module_context::types::{
    ExtractedBasenames, InventoryPaths, Markers, ModuleContexts, ModuleDecision, ModuleIdentity,
    ModuleName, PackageDirectoryName, PartialContext, RelativePath,
};
use crate::domain::project_namespace::types::{EntryPresence, ObservedPresence};
use crate::outbound::module_context::interface::ModuleContextOutboundPort;
use ryo_language::FileId;
use ryo_language::Instruments;
use ryo_language::PointName;
use ryo_language::author::types::ByteSlice;
use ryo_language::author::types::DependencyFingerprint;
use ryo_language::author::types::FilePath;
use ryo_language::author::types::ProjectDependency;
use ryo_language::author::types::ProjectDependencyState;
use ryo_language::author::types::ProjectInventoryCompleteness;
use ryo_language::author::types::Repository;
use ryo_language::author::types::ToolMessage;
use ryo_language::connection::concepts::manifest::types::ProjectRequest;
use ryo_language::connection::errors::ProjectError;
use std::collections::BTreeSet;
use std::io::ErrorKind;
use std::path::{Component, Path, PathBuf};

/// 128-bit FNV-1a offset basis for consulted dependency fingerprints.
const FNV1A_OFFSET_BASIS: u128 = 0x6c62_272e_07bb_0142_62b8_2175_6295_c58d;
/// 128-bit FNV-1a prime for consulted dependency fingerprints.
const FNV1A_PRIME: u128 = 0x0000_0000_0100_0000_0000_0000_0000_013b;

/// Computes a deterministic 128-bit FNV-1a fingerprint over `bytes`.
fn fingerprint_bytes(bytes: ByteSlice<'_>) -> DependencyFingerprint {
    let mut hash = FNV1A_OFFSET_BASIS;
    for byte in <&[u8]>::from(bytes) {
        hash ^= u128::from(*byte);
        hash = hash.wrapping_mul(FNV1A_PRIME);
    }
    DependencyFingerprint::from(hash)
}

/// Filesystem-backed package context; Given requests use only their inventory.
#[derive(Debug)]
pub(super) struct ModuleContextFilesystemAdapter<I, C, V> {
    /// Resolve disk paths and source basenames.
    context: C,
    /// Resolve a supplied inventory without filesystem probes.
    inventory: V,
    /// Kit selected by the provider composition root.
    instruments: I,
}

impl<I, C, V> ModuleContextFilesystemAdapter<I, C, V> {
    /// Bind the inputs for the lifetime of this worker.
    pub(super) const fn new(context: C, inventory: V, instruments: I) -> Self {
        Self {
            context,
            inventory,
            instruments,
        }
    }
}

/// Preserve a context lookup failure as an owned diagnostic.
fn failed(reason: ToolMessage) -> ProjectError {
    ProjectError::Context { reason }
}

/// Normalize an absolute path without accessing filesystem contents, never popping past root.
fn absolute(path: &Path) -> Result<PathBuf, ProjectError> {
    let path =
        std::path::absolute(path).map_err(|error| failed(ToolMessage::from(error.to_string())))?;
    let mut normalized = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                if matches!(
                    normalized.components().next_back(),
                    Some(Component::Normal(_))
                ) {
                    let _removed = normalized.pop();
                }
            }
            other @ (Component::Prefix(_) | Component::RootDir | Component::Normal(_)) => {
                normalized.push(other.as_os_str());
            }
        }
    }
    Ok(normalized)
}

impl<I, C: ModuleContextServicePort, V> ModuleContextFilesystemAdapter<I, C, V> {
    /// Resolves one disk file's module decision by probing `__init__.py` markers bounded at `root`.
    fn resolve_disk_file(
        &self,
        root: &Path,
        file_path: &Path,
        markers: &mut Markers,
        consulted: &mut Vec<ProjectDependency>,
    ) -> Result<ModuleDecision, ProjectError> {
        let full = absolute(&root.join(file_path))?;
        loop {
            match self.context.disk(root, &full, markers) {
                ModuleDecision::Need(marker) => {
                    let (present, fingerprint) = match std::fs::metadata(&marker) {
                        Ok(metadata) if metadata.is_file() => {
                            let bytes = std::fs::read(&marker).map_err(|error| {
                                failed(ToolMessage::from(format!(
                                    "cannot read {}: {error}",
                                    marker.display()
                                )))
                            })?;
                            (
                                true,
                                Some(fingerprint_bytes(ByteSlice::from(bytes.as_slice()))),
                            )
                        }
                        Ok(_) => (false, None),
                        Err(error) if error.kind() == ErrorKind::NotFound => (false, None),
                        Err(error) => {
                            return Err(failed(ToolMessage::from(format!(
                                "cannot inspect {}: {error}",
                                marker.display()
                            ))));
                        }
                    };
                    let RelativePath::Relative(relative) = self.context.relative_to(root, &marker)
                    else {
                        return Err(failed(ToolMessage::from(
                            MODULE_MARKER_CANNOT_BE_EXPRESSED_FROM_RUN_ROOT.to_owned(),
                        )));
                    };
                    let relative_text = relative.to_str().ok_or_else(|| {
                        failed(ToolMessage::from(
                            MODULE_MARKER_PATH_IS_NOT_UTF_8.to_owned(),
                        ))
                    })?;
                    let state = match fingerprint {
                        Some(digest) => ProjectDependencyState::Present(digest),
                        None => ProjectDependencyState::Missing,
                    };
                    consulted.push(ProjectDependency {
                        path: FilePath::from(relative_text.to_owned()),
                        state,
                    });
                    let _previous = markers.0.insert(marker, present);
                }
                complete @ (ModuleDecision::Known(_) | ModuleDecision::Unknown) => {
                    return Ok(complete);
                }
            }
        }
    }
}

/// Records every `__init__.py` marker consulted when resolving `file_path` in Given mode.
fn record_given_consulted(
    file_path: &Path,
    inventory: &BTreeSet<PathBuf>,
    completeness: ProjectInventoryCompleteness,
    consulted: &mut Vec<ProjectDependency>,
) {
    let Some(mut directory) = file_path.parent() else {
        return;
    };
    loop {
        let marker = directory.join(module_constants::INIT_FILE);
        let marker_str = marker
            .components()
            .map(|part| part.as_os_str().to_string_lossy())
            .collect::<Vec<_>>()
            .join(PATH_SEPARATOR);
        if inventory.contains(&marker) {
            consulted.push(ProjectDependency {
                path: FilePath::from(marker_str.clone()),
                state: ProjectDependencyState::Present(fingerprint_bytes(ByteSlice::from(
                    marker_str.as_bytes(),
                ))),
            });
            if directory.as_os_str().is_empty() {
                break;
            }
            let Some(parent) = directory.parent() else {
                break;
            };
            directory = parent;
        } else {
            if completeness == ProjectInventoryCompleteness::CompleteWithinDeclaredScope {
                consulted.push(ProjectDependency {
                    path: FilePath::from(marker_str),
                    state: ProjectDependencyState::Missing,
                });
            }
            break;
        }
    }
}

impl<I, C, V> ModuleContextOutboundPort for ModuleContextFilesystemAdapter<I, C, V>
where
    I: Instruments,
    C: ModuleContextServicePort + Send + Sync,
    V: InventoryContextServicePort + Send + Sync,
{
    fn resolve(&self, request: &ProjectRequest<'_>) -> Result<ModuleContexts, ProjectError> {
        self.instruments.measure(
            PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(ModuleContextFilesystemAdapter.resolve)
            )),
            || {
                if !request.files.iter().any(|file| {
                    matches!(
                        Path::new(file.as_ref())
                            .extension()
                            .and_then(|extension| extension.to_str()),
                        Some(PYTHON_EXTENSION | STUB_EXTENSION)
                    )
                }) {
                    return Ok(ModuleContexts::default());
                }
                let inventory = InventoryPaths(
                    request
                        .files
                        .iter()
                        .map(|file| PathBuf::from(file.as_ref()))
                        .collect(),
                );
                let root = match request.repository {
                    Repository::Disk => Some(absolute(Path::new(request.root.as_ref()))?),
                    Repository::Given => None,
                };
                let mut markers = Markers::default();
                let mut result = ModuleContexts::default();
                for (number, file) in request.files.iter().enumerate() {
                    let file_path = Path::new(file.as_ref());
                    if !matches!(
                        file_path
                            .extension()
                            .and_then(|extension| extension.to_str()),
                        Some(PYTHON_EXTENSION | STUB_EXTENSION)
                    ) {
                        continue;
                    }
                    let file_id = FileId::from(
                        u32::try_from(number)
                            .map_err(|error| failed(ToolMessage::from(error.to_string())))?,
                    );
                    let decision = if let Some(root) = &root {
                        self.resolve_disk_file(
                            root,
                            file_path,
                            &mut markers,
                            &mut result.consulted,
                        )?
                    } else {
                        let completeness = request.given_inventory.completeness;
                        record_given_consulted(
                            file_path,
                            &inventory,
                            completeness,
                            &mut result.consulted,
                        );
                        self.inventory.given(file_path, &inventory, completeness)
                    };
                    match decision {
                        ModuleDecision::Known(Some(module)) => {
                            let source = match &root {
                                Some(root) => absolute(&root.join(file_path))?,
                                None => file_path.to_path_buf(),
                            };
                            let ExtractedBasenames::Found(names) = self.context.basenames(&source)
                            else {
                                return Err(failed(ToolMessage::from(
                                    KNOWN_MODULE_LACKS_SOURCE_PACKAGE_BASENAMES.to_owned(),
                                )));
                            };
                            result.rows.push(ModuleIdentity {
                                file: file_id,
                                path: module.path,
                                module_name: ModuleName(<&str>::from(names.module).to_owned()),
                                package_name: PackageDirectoryName(
                                    <&str>::from(names.package).to_owned(),
                                ),
                                package_root_name: module.package_root_name,
                            });
                        }
                        ModuleDecision::Known(None) => {}
                        ModuleDecision::Unknown => result.partial = PartialContext(true),
                        ModuleDecision::Need(_) => {
                            return Err(failed(ToolMessage::from(
                                UNRESOLVED_MODULE_CONTEXT_OBSERVATION.to_owned(),
                            )));
                        }
                    }
                }
                result
                    .consulted
                    .sort_by(|left, right| left.path.cmp(&right.path));
                result.consulted.dedup();
                Ok(result)
            },
        )
    }

    fn directory_presence(
        &self,
        request: &ProjectRequest<'_>,
        path: &FilePath,
    ) -> ObservedPresence {
        self.instruments.measure(
            PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(ModuleContextFilesystemAdapter.directory_presence)
            )),
            || {
                if request.repository != Repository::Disk || request.root.as_ref().is_empty() {
                    return ObservedPresence::Unobserved;
                }
                let root = Path::new(request.root.as_ref());
                if !root.is_dir() {
                    return ObservedPresence::Unobserved;
                }
                match std::fs::metadata(root.join(path.as_ref())) {
                    Ok(metadata) if metadata.is_dir() => {
                        ObservedPresence::Observed(EntryPresence::Present)
                    }
                    Ok(_) => ObservedPresence::Observed(EntryPresence::Absent),
                    Err(error) if error.kind() == ErrorKind::NotFound => {
                        ObservedPresence::Observed(EntryPresence::Absent)
                    }
                    Err(_) => ObservedPresence::Unobserved,
                }
            },
        )
    }
}
