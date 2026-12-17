//! project_input_ports: the compiler accepts this.

use instrumentation::Off;
use ryo_language::author::concepts::files::interface::FilesServicePort;
use ryo_language::author::concepts::project_context::interface::ProjectContextServicePort;
use ryo_language::author::types::{ManifestName, PrimaryFileRole, ProjectDependencies, SourcePath};
use ryo_language::project::concepts::inputs::interface::ProjectInputsServicePort as _;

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
