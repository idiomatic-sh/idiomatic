//! Owned project inputs and their borrowed engine and port request views.
use crate::fixture_inputs;
use crate::language_capture;
use crate::language_capture::FixtureManifest;
use ryo_language::author::concepts::project_context::interface::ProjectContextServicePort as _;
use ryo_language::author::types::{
    EntryObservation, FilePath, GivenProjectInventory, ObservedEntries, ObservedEntryState,
    ProjectSearchScope, Repository, RootPath,
};
use ryo_language::connection::concepts::language_port::types::{FileNote, ProjectToRead};
use ryo_language::connection::concepts::manifest::types::{
    ManifestFile, ManifestText, ProjectRequest,
};
use ryo_language::project::concepts::inputs::interface::InputsServicePort as _;
use ryo_relations::catalog::types::Relation;
use ryo_replay::{
    Capture, ComponentKit, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase,
    ReplayError,
};
use std::fmt::Write as _;

/// Owned backing storage for a borrowed `ProjectRequest<'_>` in benchmarks.
pub(crate) struct OwnedRequest {
    /// Repository root directory.
    root: RootPath,
    /// Repository source mode.
    repository: Repository,
    /// Declared search scope.
    search_scope: ProjectSearchScope,
    /// Host-supplied repository inventory.
    given_inventory: GivenProjectInventory,
    /// Observed candidate entries.
    pub(crate) observed_entries: ObservedEntries,
    /// Manifest files supplied to the project reader.
    pub(crate) manifests: Vec<ManifestFile>,
    /// Files listed in the run.
    files: Vec<FilePath>,
    /// Requested project relations.
    pub(crate) wanted: Vec<Relation>,
}

impl OwnedRequest {
    /// Append one nonadjacent duplicate to challenge candidate handling.
    pub(crate) fn repeat_first_manifest(&mut self) -> Result<(), ReplayError> {
        let Some(first) = self.manifests.first() else {
            return Err(ReplayError::new("missing project manifest"));
        };
        self.manifests.push(first.clone());
        Ok(())
    }

    /// Borrows this owned backing storage as a zero-clone `ProjectRequest<'_>`.
    pub(crate) fn as_request(&self) -> ProjectRequest<'_> {
        ProjectRequest {
            root: &self.root,
            repository: self.repository,
            search_scope: &self.search_scope,
            given_inventory: &self.given_inventory,
            observed_entries: &self.observed_entries,
            manifests: &self.manifests,
            files: &self.files,
            notes: &[],
            wanted: &self.wanted,
        }
    }

    /// Borrow the captured manifest and file inventory for one port request.
    pub(crate) fn as_project<'a>(&'a self, notes: &'a [FileNote]) -> ProjectToRead<'a> {
        ProjectToRead {
            root: &self.root,
            repository: self.repository,
            search_scope: &self.search_scope,
            given_inventory: &self.given_inventory,
            observed_entries: &self.observed_entries,
            manifests: &self.manifests,
            files: &self.files,
            notes,
            wanted: &self.wanted,
        }
    }
}

/// Builds an `OwnedRequest` from decoded corpus manifests and files.
pub(crate) fn build_request(manifests: &[FixtureManifest], files: &[FilePath]) -> OwnedRequest {
    OwnedRequest {
        root: RootPath::from("/repo".to_owned()),
        repository: Repository::Given,
        search_scope: ProjectSearchScope::Undeclared,
        given_inventory: GivenProjectInventory::default(),
        observed_entries: ObservedEntries::default(),
        manifests: manifests
            .iter()
            .map(|manifest| ManifestFile {
                path: FilePath::from(manifest.path.clone()),
                text: ManifestText::from(String::new()),
            })
            .collect(),
        files: files.to_vec(),
        wanted: vec![Relation::WorkspaceMember, Relation::PackageDependency],
    }
}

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
    Ok(ObservedEntries::from(entries))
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
        language_capture::check_operation_count(capture, Self::OPERATION, 1)?;
        let kit = kit.at_point("ryo_language::author::concepts::project_context::service::ProjectContextService.receipt");
        Ok(Preparation {
            prepared: (observations(capture)?, kit),
            expected: text(capture, "answer.txt")?.to_owned(),
        })
    }

    fn run((entries, kit): &mut Self::Prepared) -> Self::Output<'_> {
        let context = fixture_inputs::new(kit.clone()).context();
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

/// Look up one exact path in a batch with both unique and conflicting observations.
pub(crate) struct StateReplay<const SELECT: bool = false>;

impl<const SELECT: bool> ReplayCase<RecordingKit> for StateReplay<SELECT> {
    const OPERATION: OperationId = OperationId::new(if SELECT {
        "language.project_inputs.context"
    } else {
        "language.project_context.state"
    });
    type Prepared = (ObservedEntries, FilePath, ComponentKit);
    type Expected = String;
    type Output<'a> = ObservedEntryState;

    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        language_capture::check_operation_count(capture, Self::OPERATION, 1)?;
        let path = text(capture, "path.txt")?
            .strip_suffix('\n')
            .filter(|path| !path.is_empty() && !path.contains('\n'))
            .ok_or_else(|| ReplayError::new("expected one observation path"))?;
        let kit = kit.at_point(if SELECT {
            "ryo_language::project::concepts::inputs::service::ProjectInputsService.context"
        } else {
            "ryo_language::author::concepts::project_context::service::ProjectContextService.state"
        });
        Ok(Preparation {
            prepared: (observations(capture)?, FilePath::from(path.to_owned()), kit),
            expected: text(capture, "answer.txt")?.to_owned(),
        })
    }

    fn run((entries, path, kit): &mut Self::Prepared) -> Self::Output<'_> {
        fixture_inputs::new(kit.clone())
            .context()
            .state(entries, path)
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
