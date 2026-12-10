//! The `project` use case: resolves package manifests and configuration references, and, when requested,
//! source dependencies and analyzed sources from per-file notes.

use crate::domain::catalogs::interface::Catalogs as _;
use crate::domain::catalogs::service::CatalogsService;
use crate::domain::links::interface::Links as _;
use crate::domain::links::service::LinksService;
use crate::domain::links::types::Linked;
use crate::domain::manifests::collections::manifests::{
    analyzed_source::item::AnalyzedSourceItem, file_package::item::FilePackageItem,
    manifest_diagnostic::item::ManifestDiagnosticItem,
    package_dependency::item::PackageDependencyItem, source_dependency::item::SourceDependencyItem,
    workspace_member::item::WorkspaceMemberItem,
};
use crate::domain::manifests::interface::Manifests as _;
use crate::domain::manifests::service::ManifestsService;
use crate::domain::packages::interface::Packages as _;
use crate::domain::packages::service::PackagesService;
use crate::domain::packages::types::{Fact, PackageSet};
use crate::outbound::notes::interface::NotesPort;
use ryo_language::project::interface::ProjectUseCase;
use ryo_language::{
    AbsenceCause, Bytes, FileId, FilePath, Files as _, FilesService, ManifestFile, ManifestName,
    ManifestReader, ObservedEntries, PrimaryFileRole, ProjectContext as _, ProjectContextService,
    ProjectEntries, ProjectError, ProjectRequest, Refused, Relation, Resolved, RowWriter,
    SourcePath, Support, Symbols, absent, reads_manifests,
};

/// Static dispatch over the manifest adapters of one TypeScript project request.
pub(crate) trait ManifestReaders: Send + Sync + 'static {
    /// Returns the static list of manifest file basenames claimed by these readers.
    fn manifests(&self) -> &'static [ManifestName];

    /// Reads all claimed `manifests` using `candidates` for workspace-member glob expansion,
    /// recording declared facts in `facts` and refused manifests in `refused`.
    fn read_all(
        &self,
        candidates: &[FilePath],
        manifests: &[ManifestFile],
        facts: &mut Vec<Fact>,
        refused: &mut Vec<Refused>,
    );
}

/// Collaborators injected into the TypeScript project use case.
#[derive(Debug)]
pub(crate) struct ProjectPorts<R, N> {
    /// Manifest readers factory.
    pub(crate) readers: R,
    /// Per-file note codec.
    pub(crate) notes: N,
}

/// `project`, implementing `ryo_language::project::interface::ProjectUseCase`.
pub(crate) struct ProjectContract<R, N> {
    /// Injected collaborators for manifest reading and note decoding.
    ports: ProjectPorts<R, N>,
}

impl<R, N> ProjectContract<R, N>
where
    R: ManifestReaders,
    N: NotesPort,
{
    /// Builds `ProjectContract` from its injected ports.
    #[must_use = "returns a value that should be used by the caller"]
    pub(crate) const fn new(ports: ProjectPorts<R, N>) -> Self {
        Self { ports }
    }
}

impl<R, N> ProjectUseCase for ProjectContract<R, N>
where
    R: ManifestReaders,
    N: NotesPort,
{
    type Derived = Linked;

    fn manifests(&self) -> &'static [ManifestName] {
        self.ports.readers.manifests()
    }

    fn primary_role(&self, path: SourcePath<'_>) -> PrimaryFileRole {
        FilesService.primary_role_from_manifests(path, self.manifests().iter().copied())
    }

    fn project_entries(&self, _request: &ProjectRequest, _entries: &mut ProjectEntries) {}

    fn file_entries(
        &self,
        _request: &ProjectRequest,
        _file: FileId,
        _bytes: &Bytes,
        _out: &mut ProjectEntries,
    ) {
    }

    fn file_rows(
        &self,
        _request: &ProjectRequest,
        _file: FileId,
        _bytes: &Bytes,
        observed: &ObservedEntries,
        _symbols: &mut Symbols,
        _rows: &mut impl RowWriter,
    ) -> Result<Resolved, ProjectError> {
        Ok(Resolved {
            observed_entries: ProjectContextService.receipt(observed),
            refused: Vec::new(),
            unlisted: Vec::new(),
            consulted: Vec::new(),
            derived: (),
        })
    }

    fn resolve(&self, request: &ProjectRequest) -> Result<Resolved<Linked>, ProjectError> {
        if !request
            .wanted
            .iter()
            .any(|each| ManifestsService.relations().contains(each))
        {
            return Ok(Resolved {
                observed_entries: ProjectContextService.receipt(&request.observed_entries),
                refused: Vec::new(),
                unlisted: Vec::new(),
                consulted: Vec::new(),
                derived: Linked::default(),
            });
        }
        let mut packages = PackageSet::default();
        let candidates: Vec<FilePath> = request
            .manifests
            .iter()
            .map(|manifest| manifest.path.clone())
            .collect();
        let mut facts = Vec::new();
        self.ports.readers.read_all(
            &candidates,
            &request.manifests,
            &mut facts,
            &mut packages.refused,
        );
        packages.entries = PackagesService.assembled(facts);
        let unresolved = CatalogsService.resolved(&mut packages);
        packages.refused.extend(unresolved);
        packages
            .entries
            .sort_by(|left, right| left.manifest.cmp(&right.manifest));
        packages
            .refused
            .sort_by(|left, right| left.path.as_ref().cmp(right.path.as_ref()));
        let refused = packages.refused.clone();
        let links_wanted = request
            .wanted
            .iter()
            .any(|each| matches!(each, Relation::SourceDependency | Relation::AnalyzedSource));
        let derived = if links_wanted {
            let mut notes = Vec::with_capacity(request.notes.len());
            for bytes in &request.notes {
                if let Ok(note) = self.ports.notes.note_in(bytes) {
                    notes.push(Some(note));
                } else {
                    notes.push(None);
                }
            }
            LinksService.linked(&request.files, &notes, packages)
        } else {
            Linked {
                packages,
                ..Linked::default()
            }
        };
        Ok(Resolved {
            observed_entries: ProjectContextService.receipt(&request.observed_entries),
            refused,
            unlisted: Vec::new(),
            consulted: Vec::new(),
            derived,
        })
    }

    fn package_dependency(
        &self,
    ) -> Support<ManifestReader<ryo_language::PackageDependency, Linked>> {
        reads_manifests::<PackageDependencyItem>()
    }

    fn workspace_member(&self) -> Support<ManifestReader<ryo_language::WorkspaceMember, Linked>> {
        reads_manifests::<WorkspaceMemberItem>()
    }

    fn manifest_diagnostic(
        &self,
    ) -> Support<ManifestReader<ryo_language::ManifestDiagnostic, Linked>> {
        reads_manifests::<ManifestDiagnosticItem>()
    }

    fn module_identity(&self) -> Support<ManifestReader<ryo_language::ModuleIdentity, Linked>> {
        absent(AbsenceCause::NotYetRead)
    }

    fn project_namespace_membership(
        &self,
    ) -> Support<ManifestReader<ryo_language::ProjectNamespaceMembership, Linked>> {
        absent(AbsenceCause::NotYetRead)
    }

    fn file_package(&self) -> Support<ManifestReader<ryo_language::FilePackage, Linked>> {
        reads_manifests::<FilePackageItem>()
    }

    fn source_dependency(&self) -> Support<ManifestReader<ryo_language::SourceDependency, Linked>> {
        reads_manifests::<SourceDependencyItem>()
    }

    fn analyzed_source(&self) -> Support<ManifestReader<ryo_language::AnalyzedSource, Linked>> {
        reads_manifests::<AnalyzedSourceItem>()
    }
}
