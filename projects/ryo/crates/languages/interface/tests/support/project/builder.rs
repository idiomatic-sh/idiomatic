//! Owned project inputs and their borrowed engine and port request views.
use crate::language_capture::FixtureManifest;
use ryo_language::{
    FileNote, FilePath, GivenProjectInventory, ManifestFile, ManifestText, ObservedEntries,
    ProjectRequest, ProjectSearchScope, ProjectToRead, Relation, Repository, RootPath,
};
use ryo_replay::ReplayError;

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
