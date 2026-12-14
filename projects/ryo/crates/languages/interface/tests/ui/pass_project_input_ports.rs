//! project_input_ports: the compiler accepts this.

use instrumentation::Off;
use ryo_language::{
    FilesServicePort, ManifestName, PrimaryFileRole, ProjectContextServicePort,
    ProjectDependencies, ProjectInputsServicePort as _, SourcePath,
};

struct SourceOnly;

impl FilesServicePort for SourceOnly {
    fn primary_role_from_manifests(
        &self,
        _: SourcePath<'_>,
        _: impl Iterator<Item = ManifestName>,
    ) -> PrimaryFileRole {
        PrimaryFileRole::Source
    }
}

fn require_ports(
    _: ProjectDependencies<
        impl FilesServicePort + Send + Sync + 'static,
        impl ProjectContextServicePort + Send + Sync + 'static,
    >,
) {
}

fn main() {
    require_ports(ProjectDependencies {
        files: ryo_language::factory::new(Off).files(),
        context: ryo_language::factory::new(Off).context(),
    });
    require_ports(ProjectDependencies {
        files: SourceOnly,
        context: ryo_language::factory::new(Off).context(),
    });
}
