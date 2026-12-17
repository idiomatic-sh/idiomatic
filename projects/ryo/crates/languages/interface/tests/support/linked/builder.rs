//! Captured primary file roles and project entry inventories.
use crate::language_capture;
use crate::linked_fake::MANIFEST_NAMES;
use ryo_language::author::concepts::files::interface::FilesServicePort;
use ryo_language::author::types::{FilePath, PrimaryFileRole, ProjectDependencies, SourcePath};
use ryo_language::project::concepts::inputs::interface::InputsServicePort as _;
use ryo_language::walk::concepts::bound_walk::interface::BoundWalkServicePort as _;
use ryo_language::walk::concepts::walk_dependencies::interface::WalkDependenciesServicePort;
use ryo_language::walk::concepts::walk_dependencies::types::WalkSelection;
use ryo_replay::{
    Capture, ComponentKit, Counterexample, OperationId, OracleChecks, Preparation, RecordingKit,
    ReplayCase, ReplayError,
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
        language_capture::check_operation_count(capture, Self::OPERATION, 1)?;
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
            "ryo_language::project::concepts::inputs::service::InputsService.files"
        } else {
            "ryo_language::author::concepts::files::service::FilesService.primary_role_from_manifests"
        };
        Ok(Preparation {
            prepared: (path.to_owned(), kit.at_point(point)),
            expected,
        })
    }
    fn run((path, kit): &mut Self::Prepared) -> Self::Output<'_> {
        crate::fixture_inputs::new(kit.clone())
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

impl<const MANIFEST: bool, const SELECT: bool> Counterexample<FileRoleReplay<MANIFEST, SELECT>>
    for PrimaryFileRole
{
    fn change(&mut self) -> Result<(), ReplayError> {
        *self = match self {
            Self::Source => Self::Configuration,
            Self::Configuration => Self::Source,
        };
        Ok(())
    }
}

/// The selected worker and its project must recognize the same manifest.
pub(crate) struct BindingReplay;

impl ReplayCase<RecordingKit> for BindingReplay {
    const OPERATION: OperationId = OperationId::new("language.walk_dependencies.parts");
    type Prepared = (String, ComponentKit);
    type Output<'a> = [PrimaryFileRole; 2];
    type Expected = PrimaryFileRole;

    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        language_capture::check_operation_count(capture, Self::OPERATION, 1)?;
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
        Ok(Preparation {
            prepared: (
                path.to_owned(),
                kit.at_point(
                    "ryo_language::walk::concepts::bound_walk::service::BoundWalkService.parts",
                ),
            ),
            expected,
        })
    }

    fn run((path, kit): &mut Self::Prepared) -> Self::Output<'_> {
        let service = crate::fixture_inputs::register(WalkSelection {
            instruments: kit.clone(),
            project: || ProjectDependencies {
                files: crate::fixture_inputs::new(kit.clone()).files(),
                context: crate::fixture_inputs::new(kit.clone()).context(),
            },
            worker: |recorder: ComponentKit| crate::fixture_inputs::new(recorder).files(),
        })
        .registration();
        bound_roles(service, path)
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check(
            "primary-role",
            (actual == [*expected, *expected])
                .then_some(())
                .ok_or_else(|| {
                    ReplayError::new(format!(
                        "expected {expected:?} for both policies, found {actual:?}"
                    ))
                }),
        );
    }
}

/// Apply the selected policy over the captured name, using the provider's declared manifests.
fn classify<F>(classifier: &F, path: &str) -> PrimaryFileRole
where
    F: FilesServicePort,
{
    classifier.primary_role_from_manifests(SourcePath::from(path), MANIFEST_NAMES.iter().copied())
}

/// Bind the manifest reader as a private constructor before requesting a worker.
fn bound_roles<D, F, C, W>(service: D, path: &str) -> [PrimaryFileRole; 2]
where
    D: WalkDependenciesServicePort<ComponentKit>,
    D::Project: Fn() -> ProjectDependencies<F, C>,
    D::Worker: Fn(ComponentKit) -> W + Send + Sync + 'static,
    F: FilesServicePort,
    W: FilesServicePort + 'static,
{
    let project = service.project();
    let (kit, worker) = service.into_worker();
    let bound = ryo_language::walk::concepts::bound_walk::factory::new(kit, worker, classify::<W>);
    let worker = bound.parts();
    [
        classify(&project.files, path),
        (worker.constructors)(&worker.roles, path),
    ]
}

impl Counterexample<BindingReplay> for PrimaryFileRole {
    fn change(&mut self) -> Result<(), ReplayError> {
        *self = match self {
            Self::Source => Self::Configuration,
            Self::Configuration => Self::Source,
        };
        Ok(())
    }
}
