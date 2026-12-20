//! In-memory source inventory supporting one package level and no disk.
use super::super::interface::ModuleContextOutboundPort;
use crate::domain::module_context::types::{
    ModuleContexts, ModuleDottedPath, ModuleIdentity, ModuleName, PackageDirectoryName,
    PackageRootName, PartialContext,
};
use crate::domain::project_namespace::types::ObservedPresence;
use ryo_language::FileId;
use ryo_language::author::types::{
    DependencyFingerprint, FilePath, ProjectDependency, ProjectDependencyState,
    ProjectInventoryCompleteness, Repository, ToolMessage,
};
use ryo_language::connection::concepts::manifest::types::ProjectRequest;
use ryo_language::connection::errors::ProjectError;

/// In-memory source inventory supporting one package level and no disk.
pub(crate) struct ModuleContextFake;

impl ModuleContextOutboundPort for ModuleContextFake {
    fn resolve(&self, request: &ProjectRequest<'_>) -> Result<ModuleContexts, ProjectError> {
        if request.repository == Repository::Disk {
            return Err(ProjectError::Context {
                reason: ToolMessage::from("No filesystem attached".to_owned()),
            });
        }
        assert_eq!(
            request.given_inventory.completeness,
            ProjectInventoryCompleteness::CompleteWithinDeclaredScope
        );
        let mut answer = ModuleContexts::default();
        let mut marker = |path: &str| {
            let path = FilePath::from(path.to_owned());
            let present = request.files.contains(&path);
            let state = if present {
                // All markers in this inventory represent the same empty file.
                ProjectDependencyState::Present(DependencyFingerprint::from(1_u128))
            } else {
                ProjectDependencyState::Missing
            };
            answer.consulted.push(ProjectDependency { path, state });
            present
        };
        answer.partial = PartialContext(marker("__init__.py"));
        if !answer.partial.0 {
            for (index, path) in request.files.iter().enumerate() {
                let Some((package, file)) = path.as_ref().rsplit_once('/') else {
                    continue;
                };
                assert!(!package.contains('/'));
                if !marker(&format!("{package}/__init__.py")) {
                    continue;
                }
                let stem = file.strip_suffix(".py").expect("Python source");
                answer.rows.push(ModuleIdentity {
                    file: FileId::from(u32::try_from(index).expect("fixture size")),
                    path: ModuleDottedPath(format!("{package}.{stem}")),
                    module_name: ModuleName(stem.to_owned()),
                    package_name: PackageDirectoryName(package.to_owned()),
                    package_root_name: PackageRootName(package.to_owned()),
                });
            }
        }
        answer
            .consulted
            .sort_by(|left, right| left.path.cmp(&right.path));
        answer.consulted.dedup();
        Ok(answer)
    }

    fn directory_presence(
        &self,
        _request: &ProjectRequest<'_>,
        _path: &FilePath,
    ) -> ObservedPresence {
        ObservedPresence::Unobserved
    }
}

#[cfg(test)]
#[path = "fake_test.rs"]
mod tests;
