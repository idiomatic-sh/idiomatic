//! Captured primary file roles and project entry inventories.

use crate::language_capture::check_operation_count;
use crate::linked_fake::MANIFEST_NAMES;
use ryo_language::{
    FilePath, FilesServicePort as _, PrimaryFileRole, ProjectInputsServicePort as _, SourcePath,
};
use ryo_replay::{
    Capture, ComponentKit, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase,
    ReplayError,
};

/// Classify a single path under the same worker binding as a provider.
pub(crate) struct FileRoleReplay<const MANIFEST: bool, const SELECT: bool = false>;

impl<const MANIFEST: bool, const SELECT: bool> ReplayCase<RecordingKit>
    for FileRoleReplay<MANIFEST, SELECT>
{
    const OPERATION: OperationId = OperationId::new(if SELECT {
        "language.project_inputs.files"
    } else if MANIFEST {
        "language.files.manifest"
    } else {
        "language.files.suffix"
    });
    type Prepared = (String, ComponentKit);
    type Output<'a> = PrimaryFileRole;
    type Expected = PrimaryFileRole;

    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        check_operation_count(capture, Self::OPERATION, 1)?;
        let path = std::str::from_utf8(capture.file("path.txt")?)
            .map_err(|err| ReplayError::new(err.to_string()))?;
        let path = path
            .strip_suffix('\n')
            .filter(|line| !line.is_empty() && !line.contains('\n'))
            .ok_or_else(|| ReplayError::new("expected one path"))?;
        let expected = match capture.file("role.txt")? {
            b"source\n" => PrimaryFileRole::Source,
            b"configuration\n" => PrimaryFileRole::Configuration,
            _ => return Err(ReplayError::new("invalid expected role")),
        };
        let point = if SELECT {
            "ryo_language::project::concepts::inputs::service::ProjectInputsService.files"
        } else {
            "ryo_language::author::concepts::files::service::FilesService.primary_role_from_manifests"
        };
        Ok(Preparation {
            prepared: (path.to_owned(), kit.at_point(point)),
            expected,
        })
    }
    fn run((path, kit): &mut Self::Prepared) -> Self::Output<'_> {
        ryo_language::factory::new(kit.clone())
            .files()
            .primary_role_from_manifests(
                SourcePath::from(path.as_str()),
                MANIFEST_NAMES.iter().copied(),
            )
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check(
            "primary-role",
            (actual == *expected).then_some(()).ok_or_else(|| {
                ReplayError::new(format!("expected {expected:?}, found {actual:?}"))
            }),
        );
    }
}

/// Read the pinned lexical inventory independently of the decoded request.
pub(crate) fn expected_entries(capture: &Capture) -> Result<Vec<FilePath>, ReplayError> {
    let expected = str::from_utf8(capture.file("project-entries.capture")?)
        .map_err(|error| ReplayError::new(error.to_string()))?
        .lines()
        .map(|line| FilePath::from(line.to_owned()))
        .collect::<Vec<_>>();
    if expected.is_empty() {
        return Err(ReplayError::new("missing project entries"));
    }
    Ok(expected)
}

impl<const MANIFEST: bool, const SELECT: bool>
    ryo_replay::Counterexample<FileRoleReplay<MANIFEST, SELECT>> for PrimaryFileRole
{
    fn change(&mut self) -> Result<(), ReplayError> {
        *self = match self {
            Self::Source => Self::Configuration,
            Self::Configuration => Self::Source,
        };
        Ok(())
    }
}
