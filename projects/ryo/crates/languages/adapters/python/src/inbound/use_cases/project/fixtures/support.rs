//! Shared test fixtures for `project` use case tests: zero-erasure reader factories and row collectors.

use crate::domain::links::{interface::Links as _, service::LinksService};
use crate::domain::packages::types::MetadataDemand;
use crate::fixtures::contract::QuietKit;
use crate::inbound::use_cases::project::service::{ProjectPorts, ReaderFactory};
use crate::inbound::use_cases::project::use_case::ProjectContract;
use crate::outbound::manifest_reading::factory::pep621;
use crate::outbound::manifest_reading::fixtures::fake::ManifestReadingFake;
use crate::outbound::manifest_reading::interface::ManifestReadingPort as _;
use crate::outbound::manifest_reading::types::{Claim, ManifestRead};
use crate::outbound::module_context::factory::filesystem;
use crate::outbound::notes::factory::postcard;
use ryo_language::{FileId, ManifestFile, ManifestName, Missing, ReportText, Rows};

/// Manifest basename claimed by PEP 621 and the fake manifest reader.
const PYPROJECT: &[ManifestName] = &[ManifestName::literal(b"pyproject.toml")];

/// Reader factory using the PEP 621 adapter alone.
pub(in crate::inbound::use_cases::project) struct PepReaders;

impl ReaderFactory for PepReaders {
    fn manifests(&self) -> &'static [ManifestName] {
        PYPROJECT
    }

    fn read_all(
        &self,
        available: &[ManifestFile],
        demand_of: &mut impl FnMut(&ManifestFile) -> Option<MetadataDemand>,
        on_reading: &mut impl FnMut(&ManifestFile, ManifestRead),
    ) {
        let adapter = pep621(QuietKit);
        for manifest in available {
            let Some(demand) = demand_of(manifest) else {
                continue;
            };
            if adapter.claims(&manifest.path) == Claim::Reads {
                on_reading(manifest, adapter.read(manifest, demand));
            }
        }
    }
}

/// Reader factory using `ManifestReadingFake` alone.
pub(in crate::inbound::use_cases::project) struct FakeReaders;

impl ReaderFactory for FakeReaders {
    fn manifests(&self) -> &'static [ManifestName] {
        PYPROJECT
    }

    fn read_all(
        &self,
        available: &[ManifestFile],
        demand_of: &mut impl FnMut(&ManifestFile) -> Option<MetadataDemand>,
        on_reading: &mut impl FnMut(&ManifestFile, ManifestRead),
    ) {
        for manifest in available {
            let Some(demand) = demand_of(manifest) else {
                continue;
            };
            if ManifestReadingFake.claims(&manifest.path) == Claim::Reads {
                on_reading(manifest, ManifestReadingFake.read(manifest, demand));
            }
        }
    }
}

/// Reader factory with no manifest readers.
pub(in crate::inbound::use_cases::project) struct EmptyReaders;

impl ReaderFactory for EmptyReaders {
    fn manifests(&self) -> &'static [ManifestName] {
        &[]
    }

    fn read_all(
        &self,
        _available: &[ManifestFile],
        _demand_of: &mut impl FnMut(&ManifestFile) -> Option<MetadataDemand>,
        _on_reading: &mut impl FnMut(&ManifestFile, ManifestRead),
    ) {
    }
}

/// Builds a `ProjectContract` using the PEP 621 adapter alone.
pub(in crate::inbound::use_cases::project) fn pep_contract() -> ProjectContract<
    PepReaders,
    impl crate::outbound::module_context::interface::ModuleContextPort,
    impl crate::outbound::notes::interface::NotesPort,
    QuietKit,
    impl ryo_language::Files + Send + Sync + 'static,
> {
    ProjectContract::new(ProjectPorts {
        manifests: crate::domain::manifests::service::ManifestsService::new(QuietKit),
        links: LinksService.resolver(QuietKit),
        namespace: crate::domain::project_namespace::service::ProjectNamespaceService::new(
            QuietKit,
        ),
        merging: crate::domain::merging::service::MergingService::new(QuietKit),
        files: ryo_language::author::concepts::files::factory::new(QuietKit),
        readers: PepReaders,
        module_context: filesystem(QuietKit),
        notes: postcard(QuietKit),
        instruments: QuietKit,
    })
}

/// Builds a `ProjectContract` using `ManifestReadingFake` alone.
pub(in crate::inbound::use_cases::project) fn fake_contract() -> ProjectContract<
    FakeReaders,
    impl crate::outbound::module_context::interface::ModuleContextPort,
    impl crate::outbound::notes::interface::NotesPort,
    QuietKit,
    impl ryo_language::Files + Send + Sync + 'static,
> {
    ProjectContract::new(ProjectPorts {
        manifests: crate::domain::manifests::service::ManifestsService::new(QuietKit),
        links: LinksService.resolver(QuietKit),
        namespace: crate::domain::project_namespace::service::ProjectNamespaceService::new(
            QuietKit,
        ),
        merging: crate::domain::merging::service::MergingService::new(QuietKit),
        files: ryo_language::author::concepts::files::factory::new(QuietKit),
        readers: FakeReaders,
        module_context: filesystem(QuietKit),
        notes: postcard(QuietKit),
        instruments: QuietKit,
    })
}

/// Builds a `ProjectContract` with no manifest readers.
pub(in crate::inbound::use_cases::project) fn empty_contract() -> ProjectContract<
    EmptyReaders,
    impl crate::outbound::module_context::interface::ModuleContextPort,
    impl crate::outbound::notes::interface::NotesPort,
    QuietKit,
    impl ryo_language::Files + Send + Sync + 'static,
> {
    ProjectContract::new(ProjectPorts {
        manifests: crate::domain::manifests::service::ManifestsService::new(QuietKit),
        links: LinksService.resolver(QuietKit),
        namespace: crate::domain::project_namespace::service::ProjectNamespaceService::new(
            QuietKit,
        ),
        merging: crate::domain::merging::service::MergingService::new(QuietKit),
        files: ryo_language::author::concepts::files::factory::new(QuietKit),
        readers: EmptyReaders,
        module_context: filesystem(QuietKit),
        notes: postcard(QuietKit),
        instruments: QuietKit,
    })
}

/// Counts emitted rows and collects partial causes.
#[derive(Default)]
pub(super) struct ReaderOutcome {
    /// Number of rows written.
    pub(super) rows: usize,
    /// Partial causes recorded.
    pub(super) partial: Vec<String>,
}

impl<Row> Rows<Row> for ReaderOutcome {
    fn write(&mut self, _row: Row) {
        self.rows = self.rows.saturating_add(1_usize);
    }

    fn partial(&mut self, report: ReportText<'_>, _missing: Missing) {
        self.partial.push(<&str>::from(report).to_owned());
    }

    fn partial_at(&mut self, _file: FileId, report: ReportText<'_>, missing: Missing) {
        <Self as Rows<Row>>::partial(self, report, missing);
    }
}
