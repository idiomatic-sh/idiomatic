//! A group of the contract's cases.
//!
//! The case `module_identity_only_preserves_inputs_without_projecting_or_validating`.
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::module_context::types::ModuleContexts;
use crate::domain::project_namespace::types::EntryPresence;
use crate::fixtures::contract::QuietKit;
use crate::inbound::use_cases::project::factory as project_factory;

use crate::inbound::use_cases::project::use_case::ManifestBatch;
use crate::outbound::manifest_reading::fixtures::fake::ManifestReadingFake;
use crate::outbound::manifest_reading::interface::ManifestReadingOutboundPort as _;
use crate::outbound::manifest_reading::types::{Claim, RequestedMetadata};
use crate::outbound::module_context::interface::ModuleContextOutboundPort;
use crate::outbound::notes::adapters::postcard;
use crate::types::ProjectPorts;
use ryo_language::Relation;
use ryo_language::author::types::FilePath;
use ryo_language::author::types::GivenProjectInventory;
use ryo_language::author::types::ManifestName;
use ryo_language::author::types::ObservedEntries;
use ryo_language::author::types::ProjectSearchScope;
use ryo_language::author::types::Repository;
use ryo_language::author::types::RootPath;
use ryo_language::connection::concepts::manifest::types::ManifestFile;
use ryo_language::connection::concepts::manifest::types::ManifestText;
use ryo_language::connection::concepts::manifest::types::ProjectRequest;
use ryo_language::connection::errors::ProjectError;
use ryo_language::project::concepts::provider::interface::ProviderServicePort as _;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

/// The text of the request's one manifest: not TOML, so a projection of it would refuse.
const NOT_TOML: &str = "not TOML: projection must not be attempted";

/// Manifest basename claimed by the counting reader factory.
const PYPROJECT: &[ManifestName] = &[ManifestName::literal(b"pyproject.toml")];

/// Runs the `module_identity_only_preserves_inputs_without_projecting_or_validating` scenario.
fn module_identity_only_preserves_inputs_without_projecting_or_validating() -> String {
    let mut seen: Vec<String> = Vec::new();
    let reads = Arc::new(AtomicUsize::new(0_usize));
    let (probe, lookups) = ContextProbe::around(crate::fixtures::contract::module_context());
    let attempts = Arc::clone(&reads);
    let contract = project_factory::new(
        QuietKit,
        crate::fixtures::manifest::worker(),
        move |files: &[ManifestFile], batch: &mut ManifestBatch<'_>| {
            if !files.is_empty() {
                let _previous = attempts.fetch_add(1_usize, Ordering::Relaxed);
            }
            for file in files {
                let RequestedMetadata(Some(demand)) = RequestedMetadata::from((&*batch, file))
                else {
                    continue;
                };
                if ManifestReadingFake.claims(&file.path) == Claim::Reads {
                    batch.extend([(file, ManifestReadingFake.read(file, demand))]);
                }
            }
        },
        ProjectPorts {
            packages: crate::fixtures::contract::packages(),
            dependencies: crate::fixtures::contract::dependencies(),
            manifests: crate::domain::manifests::factory::new(QuietKit),
            links: crate::domain::links::factory::new(QuietKit),
            namespace: crate::domain::project_namespace::factory::new(QuietKit),
            merging: crate::domain::merging::factory::new(QuietKit),
            files: ryo_language::author::concepts::files::factory::new(QuietKit),
            project_context: ryo_language::author::concepts::project_context::factory::new(
                QuietKit,
            ),
            manifest_names: PYPROJECT,

            module_context: probe,
            notes: postcard::factory::new(QuietKit),
        },
    );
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

impl<M> ModuleContextOutboundPort for ContextProbe<M>
where
    M: ModuleContextOutboundPort,
{
    fn resolve(&self, request: &ProjectRequest<'_>) -> Result<ModuleContexts, ProjectError> {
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
    ) -> Option<EntryPresence> {
        self.inner.directory_presence(request, path)
    }
}

type Input = ();
type Value = &'static str;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("module_identity_only_preserves_inputs_without_projecting_or_validating"),
    word: Word::Succeeds,
    input: || (),
    expect: Expect::Value("1|(1, 1)|0|true|true|true|true"),
}];

fn subject((): Input) -> Value {
    let observed = module_identity_only_preserves_inputs_without_projecting_or_validating();
    Box::leak(observed.into_boxed_str())
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
