//! The `project` use case: implements `ryo_language::project::interface::ProjectUseCase`. It says
//! which files are Cargo manifests, reads the repository's manifests through its injected
//! `ProjectPorts`, spreads parallel note analysis on the caller's worker pool, and answers every
//! manifest relation of ryo's catalog.

use crate::domain::conditions::interface::Batch as _;
use crate::domain::language::constants::COUNT_JOBS;
use crate::domain::link_state::interface::LinkState;
use crate::domain::links::collections::links::{
    analyzed_source::item::AnalyzedSourceItem, file_package::item::FilePackageItem,
    source_dependency::item::SourceDependencyItem,
};
use crate::domain::links::interface::{Links as _, MergeLinks};
use crate::domain::links::types::{LinkRun, Linked};
use crate::domain::manifests::collections::manifests::{
    manifest_diagnostic::item::ManifestDiagnosticItem,
    package_dependency::item::PackageDependencyItem, workspace_member::item::WorkspaceMemberItem,
};
use crate::domain::manifests::interface::ManifestsServicePort;
use crate::domain::manifests::interface::RustManifests;
use crate::domain::module_tree::types::ModuleSegment;
use crate::domain::package_index::interface::PackageIndex;
use crate::domain::package_index::types::{IndexedProject, ListIndex};
use crate::domain::packages::constants::{CONFIGURATION, LEGACY_CONFIGURATION};
use crate::domain::packages::interface::ReadPackages;
use crate::domain::packages::types::{PackageRefusal, Packages};
use crate::domain::paths::interface::{Paths as _, SelectProject};
use crate::domain::paths::types::{
    EntryName, FileText, ManifestSupply, PathLinking, RepoPath, Section, Settlement,
};
use crate::domain::rust_targets::types::Manifest as TargetManifest;
use crate::domain::workspaces::types::{Looking, Reason, WorkspaceConfiguration};
use crate::outbound::conditions::interface::ConditionsPort;
use crate::outbound::job_scheduling::interface::JobSchedulingPort;
use crate::outbound::manifest::interface::ManifestPort;
use crate::outbound::notes::errors::NotesError;
use crate::outbound::notes::interface::NotesPort;
use crate::outbound::pattern_matching::interface::PatternMatchingPort;
use crate::outbound::repository::interface::RepositoryPort;
use crate::types::{ProjectInputs, RustPoint};
use ryo_language::project::interface::ProjectUseCase;
use ryo_language::{
    AbsenceCause, AnalyzedSource, CountName, DependencyFingerprint, FilePackage, FilePath,
    Instruments, ManifestDiagnostic, ManifestFile, ManifestName, ManifestReader, MeasurementCount,
    ModuleIdentity, NoPerFileProject, PackageDependency, PointName, PrimaryFileRole,
    ProjectContext as _, ProjectDependency, ProjectDependencyState, ProjectError,
    ProjectNamespaceMembership, ProjectRequest, Refused, Repository, Resolved, RootPath,
    SourceDependency, SourcePath, Support, ToolMessage, WorkspaceMember, absent, reads_manifests,
};
use std::collections::{BTreeMap, BTreeSet};

/// 128-bit FNV-1a offset basis for consulted dependency fingerprints.
const FNV1A_OFFSET_BASIS: u128 = 0x6c62_272e_07bb_0142_62b8_2175_6295_c58d;
/// 128-bit FNV-1a prime for consulted dependency fingerprints.
const FNV1A_PRIME: u128 = 0x0000_0000_0100_0000_0000_0000_0000_013b;

/// Computes a deterministic 128-bit fingerprint over consulted file text.
fn fingerprint_bytes(content: &FileText) -> DependencyFingerprint {
    let mut hash = FNV1A_OFFSET_BASIS;
    for byte in content.0.as_bytes() {
        hash ^= u128::from(*byte);
        hash = hash.wrapping_mul(FNV1A_PRIME);
    }
    DependencyFingerprint::from(hash)
}

/// One file consulted during project resolution and its read state.
#[derive(Clone, Debug, PartialEq, Eq)]
struct ConsultedRead {
    /// Repository-relative path (may include `../` for configurations above root).
    path: RepoPath,
    /// Fingerprint of the read bytes, or missing.
    state: ProjectDependencyState,
}

/// Collaborator environment injected into `ProjectUseCaseImpl`.
pub(crate) trait ProjectPorts: Send + Sync {
    /// Classify manifests using the caller's measuring kit.
    type ManifestRoles: ManifestsServicePort + Send + Sync;
    /// Borrow the classifier bound when the project was linked.
    fn manifest_roles(&self) -> &Self::ManifestRoles;
    /// Repository path semantics.
    type Paths: crate::domain::paths::interface::Paths + Send + Sync;
    /// Repository path semantics.
    fn paths(&self) -> &Self::Paths;
    /// Project link analysis.
    type Links: crate::domain::links::interface::Links + Send + Sync;
    /// Project link analysis.
    fn links(&self) -> &Self::Links;
    /// Cargo platform batches.
    type Platforms: crate::domain::conditions::interface::Batch + Send + Sync;
    /// Cargo platform batches.
    fn platforms(&self) -> &Self::Platforms;
    /// Project receipt construction.
    type ProjectContext: ryo_language::ProjectContext + Send + Sync;
    /// Project receipt construction.
    fn context(&self) -> &Self::ProjectContext;

    /// Cargo manifest parser adapter.
    type Manifest: ManifestPort;
    /// Workspace glob matcher adapter.
    type Matching: PatternMatchingPort;
    /// Parallel job scheduler running on the caller's pool.
    type Scheduler: JobSchedulingPort;
    /// Platform `cfg(...)` evaluator adapter.
    type Conditions: ConditionsPort;
    /// Per-file note codec adapter.
    type Notes: NotesPort;
    /// Builds the file and package ownership index before linking.
    type Indexer: PackageIndex;
    /// Selects project work from the supplied manifest paths and requested relations.
    type Selector: SelectProject;
    /// Reads each round of Cargo package discovery.
    type PackageReader: ReadPackages;
    /// Merges per-file examination results into project links.
    type Merger: MergeLinks + Sync;
    /// Measuring kit injected at link time.
    type Kit: Instruments;

    /// Borrows the manifest parser adapter.
    fn manifest(&self) -> &Self::Manifest;

    /// Opens the repository adapter rooted at `root`.
    fn open_repository(&self, root: &RootPath) -> impl RepositoryPort;

    /// Borrows the glob matcher adapter.
    fn matching(&self) -> &Self::Matching;

    /// Borrows the job scheduler adapter.
    fn scheduler(&self) -> &Self::Scheduler;

    /// Borrows the platform condition evaluator adapter.
    fn conditions(&self) -> &Self::Conditions;

    /// Borrows the per-file notes codec adapter.
    fn notes(&self) -> &Self::Notes;

    /// Borrows the package index builder.
    fn indexer(&self) -> &Self::Indexer;
    /// Borrows the request selector.
    fn selector(&self) -> &Self::Selector;
    /// Borrows the reader for each round of the workspace search.
    fn package_reader(&self) -> &Self::PackageReader;

    /// Borrows the merger for parallel tree construction and the serial merge.
    fn merger(&self) -> &Self::Merger;

    /// Borrows the measuring kit.
    fn instruments(&self) -> &Self::Kit;
}

impl<
    Indexer,
    Selector,
    Reader,
    Paths,
    Links,
    Platforms,
    Context,
    Merger,
    Roles,
    Manifest,
    Matching,
    Scheduler,
    Conditions,
    Notes,
    Kit,
    Open,
    Repo,
> ProjectPorts
    for ProjectInputs<
        Indexer,
        Selector,
        Reader,
        Paths,
        Links,
        Platforms,
        Context,
        Merger,
        Roles,
        Manifest,
        Matching,
        Scheduler,
        Conditions,
        Notes,
        Kit,
        Open,
    >
where
    Indexer: PackageIndex + Send + Sync,
    Selector: SelectProject + Send + Sync,
    Reader: ReadPackages + Send + Sync,
    Paths: crate::domain::paths::interface::Paths + Send + Sync,
    Links: crate::domain::links::interface::Links + Send + Sync,
    Platforms: crate::domain::conditions::interface::Batch + Send + Sync,
    Context: ryo_language::ProjectContext + Send + Sync,
    Merger: MergeLinks + Send + Sync,
    Roles: ManifestsServicePort + Send + Sync,
    Manifest: ManifestPort,
    Matching: PatternMatchingPort,
    Scheduler: JobSchedulingPort,
    Conditions: ConditionsPort,
    Notes: NotesPort,
    Kit: Instruments,
    Open: Fn(&RootPath) -> Repo + Send + Sync,
    Repo: RepositoryPort,
{
    type ManifestRoles = Roles;
    type Manifest = Manifest;
    type Matching = Matching;
    type Scheduler = Scheduler;
    type Conditions = Conditions;
    type Notes = Notes;
    type Indexer = Indexer;
    type Selector = Selector;
    type PackageReader = Reader;
    type Merger = Merger;
    type Kit = Kit;

    fn manifest(&self) -> &Self::Manifest {
        &self.manifest
    }

    fn open_repository(&self, root: &RootPath) -> impl RepositoryPort {
        (self.open_repository)(root)
    }

    fn matching(&self) -> &Self::Matching {
        &self.matching
    }

    fn scheduler(&self) -> &Self::Scheduler {
        &self.scheduler
    }

    fn conditions(&self) -> &Self::Conditions {
        &self.conditions
    }

    fn notes(&self) -> &Self::Notes {
        &self.notes
    }

    fn selector(&self) -> &Self::Selector {
        &self.selector
    }

    fn manifest_roles(&self) -> &Self::ManifestRoles {
        &self.manifest_roles
    }

    type Paths = Paths;
    fn paths(&self) -> &Self::Paths {
        &self.paths
    }
    type Links = Links;
    fn links(&self) -> &Self::Links {
        &self.links
    }
    type Platforms = Platforms;
    fn platforms(&self) -> &Self::Platforms {
        &self.platforms
    }
    type ProjectContext = Context;
    fn context(&self) -> &Self::ProjectContext {
        &self.context
    }
    fn package_reader(&self) -> &Self::PackageReader {
        &self.package_reader
    }

    fn indexer(&self) -> &Self::Indexer {
        &self.indexer
    }

    fn merger(&self) -> &Self::Merger {
        &self.merger
    }

    fn instruments(&self) -> &Self::Kit {
        &self.instruments
    }
}

/// `project`, implementing `ryo_language::project::interface::ProjectUseCase`.
#[derive(Debug)]
pub(super) struct ProjectUseCaseImpl<E, L> {
    /// Injected collaborator environment.
    env: E,
    /// Number the resolved package model independently of how the environment reads it.
    /// This worker consumes the gathered paths without retaining the repository ports.
    listing: L,
}

impl<E: ProjectPorts, L: LinkState> ProjectUseCaseImpl<E, L> {
    /// Constructs `project` over its injected environment `env`.
    #[must_use = "discarding the returned value drops computed data"]
    pub(super) const fn new(env: E, listing: L) -> Self {
        Self { env, listing }
    }

    /// Runs `each` over `items` on the scheduler's worker pool, recording `rust.project.spread`.
    fn spread<T, R>(&self, items: &[T], each: &(impl Fn(ListIndex, &T) -> R + Sync)) -> Vec<R>
    where
        T: Sync,
        R: Send,
    {
        let start = self
            .env
            .instruments()
            .enter(PointName::from(RustPoint::ProjectSpread));
        let count = u64::try_from(items.len()).unwrap_or(u64::MAX);
        let results = self
            .env
            .scheduler()
            .run(items, &|at, item| each(ListIndex(usize::from(at)), item));
        self.env.instruments().leave(
            start,
            &[MeasurementCount {
                name: CountName::from(COUNT_JOBS),
                value: count.into(),
            }],
        );
        results
    }

    /// Resolves cross-file links from the manifests and per-file notes across worker threads,
    /// keeping per-file deserialized notes transient and releasing completed stage structures
    /// before allocating the next stage so peak resident memory stays minimal.
    fn linked(
        &self,
        request: &ProjectRequest<'_>,
        packages: &Packages,
        IndexedProject { kept, owners }: &IndexedProject,
    ) -> Result<Linked, NotesError> {
        let declared = self
            .spread(request.notes, &|_, raw| {
                if <&[u8]>::from(*raw).is_empty() {
                    return Ok(None);
                }
                let note = self.env.notes().note_in(*raw)?;
                Ok(Some(self.env.links().declared_in(&note)))
            })
            .into_iter()
            .collect::<Result<Vec<_>, NotesError>>()?;
        let merger = self.env.merger();
        let externs = merger.externs_in(packages);
        let names: BTreeSet<ModuleSegment> = declared
            .into_iter()
            .flatten()
            .flatten()
            .chain(
                externs
                    .by_package
                    .values()
                    .flat_map(|each| each.keys().cloned()),
            )
            .collect();
        let facts = self
            .spread(request.notes, &|_, raw| {
                if <&[u8]>::from(*raw).is_empty() {
                    return Ok(None);
                }
                let note = self.env.notes().note_in(*raw)?;
                Ok(Some(merger.facts_in(&note, &names)))
            })
            .into_iter()
            .collect::<Result<Vec<_>, NotesError>>()?;
        drop(names);
        let run = LinkRun {
            kept,
            files: request.files,
            facts: &facts,
        };
        let drawn = self.spread(&owners.directories, &|_, package| merger.draw(run, package));
        let trees: BTreeMap<_, _> = drawn
            .into_iter()
            .map(|each| (each.directory, each.trees))
            .collect();
        let examined = self.spread(request.files, &|place, file| {
            merger.examine(run, owners, &trees, &externs, place, file)
        });
        let gaps = self.env.links().gaps_in(&trees);
        drop(trees);
        drop(externs);
        Ok(merger.merged(run, gaps, examined))
    }

    /// Reads packages either from disk or from a host-supplied file list.
    fn packages_in(
        &self,
        given: &Section<&[FilePath]>,
        root: &RootPath,
        supplied: &[ManifestFile],
        consulted: &mut Vec<ConsultedRead>,
    ) -> Packages {
        let repository = self.env.open_repository(root);
        let paths = self.env.package_reader().candidates(supplied);
        let mut looking = Looking::default();
        looking
            .manifests
            .seen
            .extend(supplied.iter().map(|manifest| {
                (
                    RepoPath(manifest.path.as_ref().into()),
                    self.parsed(&FileText(manifest.text.as_ref().into())),
                )
            }));
        let mut configurations = CargoConfigurations {
            paths: self.env.paths(),
            repository: &repository,
            parser: self.env.manifest(),
            refused: Vec::new(),
        };
        loop {
            let mut packages = self.env.package_reader().read(&paths, &mut looking);
            if self.env.package_reader().settled(&looking) == Settlement::Settled {
                if !configurations.refused.is_empty() {
                    packages.refused.extend(configurations.refused);
                    packages.refused.sort();
                    packages.refused.dedup();
                }
                return packages;
            }
            self.env.paths().fulfil(&mut looking.manifests, |path| {
                let text = match given {
                    Section::Present(_) => Section::Absent,
                    Section::Absent => {
                        let read = repository.text(path);
                        let state = match &read {
                            Section::Present(content) => {
                                ProjectDependencyState::Present(fingerprint_bytes(content))
                            }
                            Section::Absent => ProjectDependencyState::Missing,
                        };
                        consulted.push(ConsultedRead {
                            path: path.clone(),
                            state,
                        });
                        read
                    }
                };
                let content = self
                    .env
                    .paths()
                    .present(text)
                    .ok_or_else(|| Reason(path.0.clone()))?;
                self.parsed(&content)
            });
            self.env
                .paths()
                .fulfil(&mut looking.directories, |directory| match given {
                    Section::Present(files) => {
                        self.env.paths().entries_among(files, supplied, directory)
                    }
                    Section::Absent => repository.entries(directory).0,
                });
            self.fulfil_matches(&mut looking);
            self.env
                .paths()
                .fulfil(&mut looking.configurations, |directory| match given {
                    Section::Present(_) => Vec::new(),
                    Section::Absent => configurations.read(directory, consulted),
                });
            self.env
                .platforms()
                .resolve(&mut looking.platforms, |platform| {
                    self.env.conditions().show(platform)
                });
        }
    }

    /// Evaluates every pending `(pattern, name)` match, compiling each distinct glob pattern once
    /// per wave and propagating invalid-pattern errors into `looking.matches.seen`.
    fn fulfil_matches(&self, looking: &mut Looking) {
        let wanted = std::mem::take(&mut looking.matches.wanted);
        let mut by_pattern: BTreeMap<
            crate::domain::rust_targets::types::Pattern,
            Vec<crate::domain::workspaces::types::SegmentMatch>,
        > = BTreeMap::new();
        for item in wanted {
            by_pattern
                .entry(item.pattern.clone())
                .or_default()
                .push(item);
        }
        for (pattern, group) in by_pattern {
            if let [single] = group.as_slice() {
                let outcome = self
                    .env
                    .matching()
                    .matches(&pattern, &single.name)
                    .map_err(|error| Reason(error.to_string().into()));
                drop(looking.matches.seen.insert(single.clone(), outcome));
                continue;
            }
            let names: Vec<&EntryName> = group.iter().map(|item| &item.name).collect();
            match self.env.matching().match_batch(&pattern, &names) {
                Ok(outcomes) => {
                    for (item, outcome) in group.into_iter().zip(outcomes) {
                        drop(looking.matches.seen.insert(item, Ok(outcome)));
                    }
                }
                Err(error) => {
                    let reason = Reason(error.to_string().into());
                    for item in group {
                        drop(looking.matches.seen.insert(item, Err(reason.clone())));
                    }
                }
            }
        }
    }

    /// Parses one manifest's text into `TargetManifest`.
    fn parsed(&self, text: &FileText) -> Result<TargetManifest, Reason> {
        self.env
            .manifest()
            .read(text)
            .map_err(|error| Reason(error.to_string().into()))
    }
}

/// Cargo configuration lookup bound to one project request.
struct CargoConfigurations<'a, R, M, P> {
    /// Project-relative path operations.
    paths: &'a P,
    /// The same rooted repository used to discover packages.
    repository: &'a R,
    /// The composition root's manifest and configuration parser.
    parser: &'a M,
    /// Configuration errors accumulated across package discovery rounds.
    refused: Vec<PackageRefusal>,
}

impl<R: RepositoryPort, M: ManifestPort, P: crate::domain::paths::interface::Paths>
    CargoConfigurations<'_, R, M, P>
{
    /// Read configurations from the nearest directory upward. At each level Cargo prefers
    /// `.cargo/config` over `.cargo/config.toml`. Record the paths used for that decision.
    fn read(
        &mut self,
        directory: &RepoPath,
        consulted: &mut Vec<ConsultedRead>,
    ) -> Vec<WorkspaceConfiguration> {
        let legacy = self
            .repository
            .above(directory, &EntryName(LEGACY_CONFIGURATION.into()))
            .0;
        let current = self
            .repository
            .above(directory, &EntryName(CONFIGURATION.into()))
            .0;
        legacy
            .into_iter()
            .zip(current)
            .filter_map(|(old, modern)| {
                let (look, name) = if matches!(old.text, Section::Present(_)) {
                    (old, LEGACY_CONFIGURATION)
                } else {
                    consulted.push(ConsultedRead {
                        path: self.paths.found_above(
                            directory,
                            old.height,
                            &EntryName(LEGACY_CONFIGURATION.into()),
                        ),
                        state: ProjectDependencyState::Missing,
                    });
                    (modern, CONFIGURATION)
                };
                let config_path =
                    self.paths
                        .found_above(directory, look.height, &EntryName(name.into()));
                let state = match &look.text {
                    Section::Present(content) => {
                        ProjectDependencyState::Present(fingerprint_bytes(content))
                    }
                    Section::Absent => ProjectDependencyState::Missing,
                };
                consulted.push(ConsultedRead {
                    path: config_path.clone(),
                    state,
                });
                let Section::Present(text) = &look.text else {
                    return None;
                };
                let config = match self.parser.configuration(text) {
                    Ok(parsed) => parsed,
                    Err(error) => {
                        self.refused.push(PackageRefusal {
                            manifest: config_path,
                            reason: Reason(error.to_string().into()),
                        });
                        return None;
                    }
                };
                Some(WorkspaceConfiguration {
                    target_dir: match &config.target_dir {
                        Section::Present(written) => Section::Present(self.repository.placed(
                            directory,
                            look.height,
                            written,
                        )),
                        Section::Absent => Section::Absent,
                    },
                })
            })
            .collect()
    }
}

/// Deduplicates and sorts consulted reads by path, preserving first-observed state per path.
fn dedup_consulted(reads: Vec<ConsultedRead>) -> Vec<ProjectDependency> {
    let mut by_path: BTreeMap<RepoPath, ProjectDependencyState> = BTreeMap::new();
    for item in reads {
        let _: &mut ProjectDependencyState = by_path.entry(item.path).or_insert(item.state);
    }
    by_path
        .into_iter()
        .map(|(path, state)| ProjectDependency {
            path: FilePath::from(path.0.into_string()),
            state,
        })
        .collect()
}

impl<E: ProjectPorts, L: LinkState> ProjectUseCase for ProjectUseCaseImpl<E, L> {
    type Derived = Linked;
    type PerFile = NoPerFileProject;

    fn per_file(&self) -> ryo_language::PerFileHandle<'_, Self::PerFile> {
        ryo_language::PerFileHandle::Unsupported
    }

    fn manifests(&self) -> &'static [ManifestName] {
        self.env.manifest_roles().names()
    }

    fn primary_role(&self, path: SourcePath<'_>) -> PrimaryFileRole {
        self.env.instruments().measure(
            PointName::from(concat!(
                module_path!(),
                stringify!(::),
                // Preserve the published clock ID across implementation renames.
                stringify!(ProjectContract.primary_role)
            )),
            || self.env.manifest_roles().primary_role(path),
        )
    }

    fn entry_source(&self) -> ryo_language::ProjectEntrySource<'_, Self> {
        ryo_language::ProjectEntrySource::Absent
    }

    fn resolve(&self, request: &ProjectRequest<'_>) -> Result<Resolved<Linked>, ProjectError> {
        let receipt = self.env.context().receipt(request.observed_entries);
        if self.env.selector().supply_of(request.manifests) == ManifestSupply::NoManifest {
            return Ok(Resolved {
                observed_entries: receipt,
                refused: Vec::new(),
                unlisted: Vec::new(),
                consulted: Vec::new(),
                derived: Linked::default(),
            });
        }
        let mut found = Vec::new();
        let packages = match request.repository {
            Repository::Disk => self.packages_in(
                &Section::Absent,
                request.root,
                request.manifests,
                &mut found,
            ),
            Repository::Given => self.packages_in(
                &Section::Present(request.files),
                request.root,
                request.manifests,
                &mut found,
            ),
        };
        let consulted = dedup_consulted(found);
        let refused = packages
            .refused
            .iter()
            .map(|each| Refused {
                path: FilePath::from(each.manifest.0.to_string()),
                reason: ToolMessage::from(each.reason.0.to_string()),
            })
            .collect();
        // Each resolved model belongs to this request. The linked project writes only
        // its wanted relations before dropping the model.
        let link = self.env.selector().linking_of(request.wanted) == PathLinking::Asked;
        let place = request
            .wanted
            .contains(&ryo_language::Relation::FilePackage);
        let mut derived = Linked::default();
        // The PackageIndexBuilder.build measurement covers both consumers. A joint request
        // borrows the index for linking before handing it to placement, so it records one build.
        if link || place {
            let index = self
                .env
                .indexer()
                .build(request.files, &packages.outputs, &packages.roots);
            if link {
                derived = self.linked(request, &packages, &index)?;
            }
            if place {
                derived.placement = self.env.merger().packaged_in(request.files, index);
            }
        }
        // Every resolution needs the unlisted suffix. Gather its names once under project
        // resolution. LinkStateService.located_of measures only numbering and runs once per
        // request that needs IDs, regardless of how many relation readers consume them.
        let names = self.env.package_reader().named_manifests(&packages);
        // Keep the suffix in path order, matching the numbers assigned by the listing worker.
        let unlisted = names
            .iter()
            .filter(|manifest| {
                request
                    .files
                    .binary_search_by(|file| file.as_ref().cmp(&*manifest.0))
                    .is_err()
            })
            .map(|manifest| FilePath::from(manifest.0.to_string()))
            .collect();
        derived.located = Some(
            if place
                || request.wanted.iter().any(|relation| {
                    matches!(
                        relation,
                        ryo_language::Relation::WorkspaceMember
                            | ryo_language::Relation::PackageDependency
                    )
                })
            {
                self.listing.located_of(request.files, names, packages)
            } else {
                crate::domain::packages::types::Located {
                    packages,
                    listed: None,
                }
            },
        );
        Ok(Resolved {
            observed_entries: receipt,
            refused,
            unlisted,
            consulted,
            derived,
        })
    }

    fn package_dependency<Worker>(
        &self,
    ) -> Support<ManifestReader<PackageDependency, Linked, Worker>>
    where
        Worker: Instruments,
    {
        reads_manifests::<<RustManifests as ryo_language::ManifestPlan<Self>>::PackageDependency, _>(
        )
    }

    fn workspace_member<Worker>(&self) -> Support<ManifestReader<WorkspaceMember, Linked, Worker>>
    where
        Worker: Instruments,
    {
        reads_manifests::<<RustManifests as ryo_language::ManifestPlan<Self>>::WorkspaceMember, _>()
    }

    fn source_dependency<Worker>(&self) -> Support<ManifestReader<SourceDependency, Linked, Worker>>
    where
        Worker: Instruments,
    {
        reads_manifests::<<RustManifests as ryo_language::ManifestPlan<Self>>::SourceDependency, _>(
        )
    }

    fn manifest_diagnostic<Worker>(
        &self,
    ) -> Support<ManifestReader<ManifestDiagnostic, Linked, Worker>>
    where
        Worker: Instruments,
    {
        reads_manifests::<<RustManifests as ryo_language::ManifestPlan<Self>>::ManifestDiagnostic, _>(
        )
    }

    fn module_identity<Worker>(&self) -> Support<ManifestReader<ModuleIdentity, Linked, Worker>>
    where
        Worker: Instruments,
    {
        absent(AbsenceCause::NotYetRead)
    }

    fn project_namespace_membership<Worker>(
        &self,
    ) -> Support<ManifestReader<ProjectNamespaceMembership, Linked, Worker>>
    where
        Worker: Instruments,
    {
        absent(AbsenceCause::NotYetRead)
    }

    fn file_package<Worker>(&self) -> Support<ManifestReader<FilePackage, Linked, Worker>>
    where
        Worker: Instruments,
    {
        reads_manifests::<<RustManifests as ryo_language::ManifestPlan<Self>>::FilePackage, _>()
    }

    fn analyzed_source<Worker>(&self) -> Support<ManifestReader<AnalyzedSource, Linked, Worker>>
    where
        Worker: Instruments,
    {
        reads_manifests::<<RustManifests as ryo_language::ManifestPlan<Self>>::AnalyzedSource, _>()
    }
}

impl<P> ryo_language::ManifestPlan<P> for RustManifests
where
    P: ProjectUseCase<Derived = Linked, PerFile = NoPerFileProject>,
{
    type AnalyzedSource = AnalyzedSourceItem;
    type FilePackage = FilePackageItem;
    type ManifestDiagnostic = ManifestDiagnosticItem;
    type ModuleIdentity = ryo_language::RegisteredManifest;
    type PackageDependency = PackageDependencyItem;
    type ProjectNamespaceMembership = ryo_language::RegisteredManifest;
    type SourceDependency = SourceDependencyItem;
    type WorkspaceMember = WorkspaceMemberItem;
}
