//! A group of the contract's cases.
//!
//! The case `module_identity_only_preserves_inputs_without_projecting_or_validating`.

use crate::domain::links::{interface::Links as _, service::LinksService};
use crate::domain::packages::types::MetadataDemand;
use crate::fixtures::contract::QuietKit;
use crate::inbound::use_cases::project::factory as project_factory;
use crate::inbound::use_cases::project::service::{ProjectPorts, ReaderFactory};
use crate::outbound::manifest_reading::fixtures::fake::ManifestReadingFake;
use crate::outbound::manifest_reading::interface::ManifestReadingPort as _;
use crate::outbound::manifest_reading::types::{Claim, ManifestRead};
use crate::outbound::module_context::interface::ModuleContextPort;
use crate::outbound::notes::factory::postcard;
use ryo_language::ProjectInputsServicePort as _;
use ryo_language::project::interface::ProjectUseCase as _;
use ryo_language::{
    FilePath, GivenProjectInventory, ManifestFile, ManifestName, ManifestText, ObservedEntries,
    ProjectError, ProjectRequest, ProjectSearchScope, Relation, Repository, RootPath,
};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

/// The text of the request's one manifest: not TOML, so a projection of it would refuse.
const NOT_TOML: &str = "not TOML: projection must not be attempted";

/// Manifest basename claimed by the counting reader factory.
const PYPROJECT: &[ManifestName] = &[ManifestName::literal(b"pyproject.toml")];

/// Reader factory counting any invocation that attempts to read non-empty manifests.
struct NoProjectionFactory {
    /// Count of read attempts.
    reads: Arc<AtomicUsize>,
}

impl ReaderFactory for NoProjectionFactory {
    fn manifests(&self) -> &'static [ManifestName] {
        PYPROJECT
    }

    fn read_all(
        &self,
        available: &[ManifestFile],
        demand_of: &mut impl FnMut(&ManifestFile) -> Option<MetadataDemand>,
        on_reading: &mut impl FnMut(&ManifestFile, ManifestRead),
    ) {
        if !available.is_empty() {
            let _prev = self.reads.fetch_add(1_usize, Ordering::Relaxed);
        }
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

/// Runs the `module_identity_only_preserves_inputs_without_projecting_or_validating` scenario.
pub(crate) fn module_identity_only_preserves_inputs_without_projecting_or_validating() -> String {
    let mut seen: Vec<String> = Vec::new();
    let reads = Arc::new(AtomicUsize::new(0_usize));
    let (probe, lookups) = ContextProbe::around(
        crate::outbound::module_context::factory::filesystem(QuietKit),
    );
    let contract = project_factory::new(ProjectPorts {
        manifests: crate::domain::manifests::service::ManifestsService::new(QuietKit),
        links: LinksService.resolver(QuietKit),
        namespace: crate::domain::project_namespace::service::ProjectNamespaceService::new(
            QuietKit,
        ),
        merging: crate::domain::merging::service::MergingService::new(QuietKit),
        files: ryo_language::factory::new(QuietKit).files(),
        project_context: ryo_language::factory::new(QuietKit).context(),
        readers: NoProjectionFactory {
            reads: Arc::clone(&reads),
        },
        module_context: probe,
        notes: postcard(QuietKit),
        instruments: QuietKit,
    });
    let search_scope = ProjectSearchScope::default();
    let given_inventory = GivenProjectInventory::default();
    let observed_entries = ObservedEntries::default();
    let root = RootPath::from("project".to_owned());
    let files = [FilePath::from("module.py".to_owned())];
    let manifests = [ManifestFile {
        path: FilePath::from("pyproject.toml".to_owned()),
        text: ManifestText::from(NOT_TOML.to_owned()),
    }];
    let wanted = [Relation::ModuleIdentity];
    let request = ProjectRequest {
        search_scope: &search_scope,
        given_inventory: &given_inventory,
        observed_entries: &observed_entries,
        repository: Repository::Given,
        root: &root,
        files: &files,
        notes: &[],
        manifests: &manifests,
        wanted: &wanted,
    };
    let outcome = contract.resolve(&request);
    seen.push(format!("{:?}", lookups.count()));
    seen.push(format!("{:?}", lookups.manifests()));
    seen.push(format!("{:?}", reads.load(Ordering::Relaxed)));
    match outcome {
        Ok(resolved) => {
            seen.push(format!("{:?}", resolved.refused.is_empty()));
            seen.push(format!(
                "{:?}",
                resolved.derived.packages.packages.is_empty()
            ));
            seen.push(format!(
                "{:?}",
                resolved.derived.manifest_validation.files.is_empty()
            ));
            seen.push(format!(
                "{:?}",
                resolved.derived.manifest_validation.incomplete.is_empty()
            ));
        }
        Err(error) => seen.push(format!("{error:?}")),
    }
    seen.join("|")
}

/// A module context probe counting lookups and verifying manifests remain untouched.
struct ContextProbe<M> {
    /// Wrapped module context adapter.
    inner: M,
    /// Shared counters observed by the test.
    seen: Arc<Seen>,
}

/// Counters recorded by `ContextProbe`.
#[derive(Default)]
struct Seen {
    /// Total resolve calls.
    lookups: AtomicUsize,
    /// Total manifests seen across resolve calls.
    manifests: AtomicUsize,
    /// Manifests whose text matched `NOT_TOML`.
    unchanged: AtomicUsize,
}

/// Read handle for `ContextProbe` counters.
struct Lookups(Arc<Seen>);

impl Lookups {
    /// Number of resolve calls observed.
    fn count(&self) -> usize {
        self.0.lookups.load(Ordering::Relaxed)
    }

    /// `(total_manifests, unchanged_manifests)` seen across resolve calls.
    fn manifests(&self) -> (usize, usize) {
        (
            self.0.manifests.load(Ordering::Relaxed),
            self.0.unchanged.load(Ordering::Relaxed),
        )
    }
}

impl<M> ContextProbe<M> {
    /// Wraps `inner` with a counter probe.
    fn around(inner: M) -> (Self, Lookups) {
        let seen = Arc::new(Seen::default());
        (
            Self {
                inner,
                seen: Arc::clone(&seen),
            },
            Lookups(seen),
        )
    }
}

impl<M> ModuleContextPort for ContextProbe<M>
where
    M: ModuleContextPort,
{
    fn resolve(
        &self,
        request: &ProjectRequest<'_>,
    ) -> Result<crate::domain::module_context::types::ModuleContexts, ProjectError> {
        let _previous_lookups = self.seen.lookups.fetch_add(1_usize, Ordering::Relaxed);
        let _previous_manifests = self
            .seen
            .manifests
            .fetch_add(request.manifests.len(), Ordering::Relaxed);
        let unchanged = request
            .manifests
            .iter()
            .filter(|manifest| manifest.text.as_ref() == NOT_TOML)
            .count();
        let _previous_unchanged = self.seen.unchanged.fetch_add(unchanged, Ordering::Relaxed);
        self.inner.resolve(request)
    }

    fn directory_presence(
        &self,
        request: &ProjectRequest<'_>,
        path: &FilePath,
    ) -> Option<crate::domain::project_namespace::types::EntryPresence> {
        self.inner.directory_presence(request, path)
    }
}
