//! Captured primary file roles and project entry inventories.

use crate::language_capture::check_operation_count;
use crate::linked_fake::MANIFEST_NAMES;
use ryo_language::{FilePath, Files as _, FilesService, PrimaryFileRole, SourcePath};
use ryo_replay::{
    Capture, ComponentKit, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase,
    ReplayError,
};

/// Classify a single path under the same worker binding as a provider.
pub(crate) struct FileRoleReplay<const MANIFEST: bool>;

impl<const MANIFEST: bool> ReplayCase<RecordingKit> for FileRoleReplay<MANIFEST> {
    const OPERATION: OperationId = OperationId::new(if MANIFEST {
        "language.files.manifest"
    } else {
        "language.files.suffix"
    });
    type Prepared = (String, FilesService<ComponentKit>);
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
        Ok(Preparation {
            prepared: (path.to_owned(), FilesService::new(kit.at_point("ryo_language::author::concepts::files::service::FilesService.primary_role_from_manifests"))),
            expected,
        })
    }
    fn run((path, files): &mut Self::Prepared) -> Self::Output<'_> {
        files.primary_role_from_manifests(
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

impl<const MANIFEST: bool> ryo_replay::Counterexample<FileRoleReplay<MANIFEST>>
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

use ryo_language::author::concepts::project_context::factory;
use ryo_language::{
    EntryObservation, ObservedEntries, ObservedEntryState, ProjectContextServicePort as _,
};

/// Read a handwritten request or its independent answer before timing the service.
fn text<'a>(capture: &'a Capture, file: &str) -> Result<&'a str, ReplayError> {
    str::from_utf8(capture.file(file)?).map_err(|error| ReplayError::new(error.to_string()))
}

/// Preserve input order until the host constructs its immutable batch.
fn observations(capture: &Capture) -> Result<ObservedEntries, ReplayError> {
    let mut entries = Vec::new();
    for line in text(capture, "entries.txt")?.lines() {
        let (path, state) = line
            .rsplit_once(' ')
            .filter(|(path, _)| !path.is_empty())
            .ok_or_else(|| ReplayError::new("expected a path and state"))?;
        let state = match state {
            "file" => ObservedEntryState::File,
            "directory" => ObservedEntryState::Directory,
            "other" => ObservedEntryState::Other,
            "missing" => ObservedEntryState::Missing,
            "unknown" => ObservedEntryState::Unknown,
            _ => return Err(ReplayError::new("invalid observation state")),
        };
        entries.push(EntryObservation {
            path: FilePath::from(path.to_owned()),
            state,
        });
    }
    Ok(ObservedEntries::new(entries))
}

/// Stable labels written in the independent answer files.
fn state_name(state: ObservedEntryState) -> &'static str {
    match state {
        ObservedEntryState::File => "File",
        ObservedEntryState::Directory => "Directory",
        ObservedEntryState::Other => "Other",
        ObservedEntryState::Missing => "Missing",
        ObservedEntryState::Unknown => "Unknown",
    }
}

/// The receipt must borrow the entire original slice, including equal paths in stable order.
pub(crate) struct ReceiptReplay;

impl ReplayCase<RecordingKit> for ReceiptReplay {
    const OPERATION: OperationId = OperationId::new("language.project_context.receipt");
    type Prepared = (ObservedEntries, ComponentKit);
    type Expected = String;
    type Output<'a> = Option<&'a [EntryObservation]>;

    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        check_operation_count(capture, Self::OPERATION, 1)?;
        let kit = kit.at_point("ryo_language::author::concepts::project_context::service::ProjectContextService.receipt");
        Ok(Preparation {
            prepared: (observations(capture)?, kit),
            expected: text(capture, "answer.txt")?.to_owned(),
        })
    }

    fn run((entries, kit): &mut Self::Prepared) -> Self::Output<'_> {
        let context = factory::new(kit.clone());
        let receipt = context.receipt(entries);
        // Only the batch outlives the local service. Require identical address and length.
        let batch = entries.as_slice();
        std::ptr::eq(receipt, batch).then_some(batch)
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check(
            "ordered-receipt",
            actual
                .ok_or_else(|| ReplayError::new("receipt did not borrow the whole batch"))
                .and_then(|entries| {
                    let mut answer = String::new();
                    for entry in entries {
                        use std::fmt::Write as _;
                        writeln!(
                            answer,
                            "{} {}",
                            entry.path.as_ref(),
                            state_name(entry.state)
                        )
                        .map_err(|error| ReplayError::new(error.to_string()))?;
                    }
                    (answer == *expected)
                        .then_some(())
                        .ok_or_else(|| ReplayError::new(format!("unexpected receipt {answer}")))
                }),
        );
    }
}

/// Distinguish an explicitly missing candidate from an unobserved path.
pub(crate) struct StateReplay;

impl ReplayCase<RecordingKit> for StateReplay {
    const OPERATION: OperationId = OperationId::new("language.project_context.state");
    type Prepared = (ObservedEntries, FilePath, ComponentKit);
    type Expected = String;
    type Output<'a> = ObservedEntryState;

    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        check_operation_count(capture, Self::OPERATION, 1)?;
        let path = text(capture, "path.txt")?
            .strip_suffix('\n')
            .filter(|path| !path.is_empty() && !path.contains('\n'))
            .ok_or_else(|| ReplayError::new("expected one observation path"))?;
        let kit = kit.at_point(
            "ryo_language::author::concepts::project_context::service::ProjectContextService.state",
        );
        Ok(Preparation {
            prepared: (observations(capture)?, FilePath::from(path.to_owned()), kit),
            expected: text(capture, "answer.txt")?.to_owned(),
        })
    }

    fn run((entries, path, kit): &mut Self::Prepared) -> Self::Output<'_> {
        factory::new(kit.clone()).state(entries, path)
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check(
            "entry-state",
            (expected.strip_suffix('\n') == Some(state_name(actual)))
                .then_some(())
                .ok_or_else(|| {
                    ReplayError::new(format!("unexpected path state {}", state_name(actual)))
                }),
        );
    }
}
