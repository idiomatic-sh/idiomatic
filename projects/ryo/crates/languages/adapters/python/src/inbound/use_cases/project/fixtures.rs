//! Shared test fixtures for `project` use case tests.
use crate::domain::links::interface::LinksServicePort;
use crate::domain::links::types::Linked;
use crate::fixtures::contract::QuietKit;
use crate::inbound::use_cases::project::factory as project_factory;
use ryo_language::project::concepts::provider::interface::PerFileServicePort as PerFileProject;

use crate::inbound::use_cases::project::use_case::ManifestBatch;
use crate::outbound::manifest_reading::adapters::pep621;
use crate::outbound::manifest_reading::fixtures::fake::ManifestReadingFake;
use crate::outbound::manifest_reading::interface::ManifestReadingOutboundPort as _;
use crate::outbound::manifest_reading::types::{Claim, RequestedMetadata};
use crate::outbound::notes::adapters::postcard;
use crate::types::ProjectPorts;
use ryo_language::FileId;
use ryo_language::Missing;
use ryo_language::ReportText;
use ryo_language::RowsServicePort as Rows;
use ryo_language::author::types::ManifestName;
use ryo_language::connection::concepts::manifest::types::ManifestFile;
use ryo_language::project::concepts::provider::interface::ProviderServicePort as ProjectUseCase;

/// Manifest basename claimed by PEP 621 and the fake manifest reader.
const PYPROJECT: &[ManifestName] = &[ManifestName::literal(b"pyproject.toml")];

/// Bind the selected manifest readers and import resolver through the project factory.
pub(super) fn project_contract<R>(
    manifest_names: &'static [ManifestName],
    readers: R,
    links: impl LinksServicePort + Send + Sync,
) -> impl ProjectUseCase<Derived = Linked> + PerFileProject
where
    R: Fn(&[ManifestFile], &mut ManifestBatch<'_>) + Send + Sync,
{
    project_factory::new(
        QuietKit,
        crate::fixtures::manifest::worker(),
        readers,
        ProjectPorts {
            packages: crate::fixtures::contract::packages(),
            dependencies: crate::fixtures::contract::dependencies(),
            manifests: crate::domain::manifests::factory::new(QuietKit),
            links,
            namespace: crate::domain::project_namespace::factory::new(QuietKit),
            merging: crate::domain::merging::factory::new(QuietKit),
            files: ryo_language::author::concepts::files::factory::new(QuietKit),
            project_context: ryo_language::author::concepts::project_context::factory::new(
                QuietKit,
            ),
            manifest_names,
            module_context: crate::fixtures::contract::module_context(),
            notes: postcard::factory::new(QuietKit),
        },
    )
}

/// Builds the project use case using the PEP 621 adapter alone.
pub(super) fn pep_contract() -> impl ProjectUseCase<Derived = Linked> + PerFileProject {
    let adapter = pep621::factory::new(crate::fixtures::contract::requirement_ports(), QuietKit);
    project_contract(
        PYPROJECT,
        move |files, batch| {
            for file in files {
                let RequestedMetadata(Some(demand)) = RequestedMetadata::from((&*batch, file))
                else {
                    continue;
                };
                if adapter.claims(&file.path) == Claim::Reads {
                    batch.extend([(file, adapter.read(file, demand))]);
                }
            }
        },
        crate::domain::links::factory::new(QuietKit),
    )
}

/// Builds the project use case using `ManifestReadingFake` alone.
pub(super) fn fake_contract() -> impl ProjectUseCase<Derived = Linked> + PerFileProject {
    project_contract(
        PYPROJECT,
        fake_read,
        crate::domain::links::factory::new(QuietKit),
    )
}

/// Builds the project use case with no manifest readers.
pub(super) fn empty_contract() -> impl ProjectUseCase<Derived = Linked> + PerFileProject {
    project_contract(&[], |_, _| {}, crate::domain::links::factory::new(QuietKit))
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

#[cfg(test)]
mod independent_applicability_test;

#[cfg(test)]
mod links_and_receipts_test;

#[cfg(test)]
mod module_identity_only_test;

#[cfg(test)]
mod namespace_partial_test;

#[cfg(test)]
mod primary_metadata_rejection_test;

/// Use the deliberately narrow fake adapter for every file in this request.
fn fake_read(files: &[ManifestFile], batch: &mut ManifestBatch<'_>) {
    for file in files {
        let RequestedMetadata(Some(demand)) = RequestedMetadata::from((&*batch, file)) else {
            continue;
        };
        if ManifestReadingFake.claims(&file.path) == Claim::Reads {
            batch.extend([(file, ManifestReadingFake.read(file, demand))]);
        }
    }
}
