//! The `project` use case: implements `ryo_language::project::concepts::provider::interface::ProviderServicePort`. It says
//! which files are Cargo manifests, reads the repository's manifests through its injected
//! services, spreads parallel note analysis on the caller's worker pool, and answers every
//! manifest relation of ryo's catalog.
use crate::domain::conditions::interface::ConditionsServicePort as Batch;
use crate::domain::language::constants::{COUNT_JOBS, UNORDERED_PROJECT, UNPAIRED_NOTES};
use crate::domain::link_state::interface::LinkStateServicePort as LinkState;
use crate::domain::links::interface::LinksServicePort as Links;
use crate::domain::links::types::{FileExaminations, LinkRun, Linked, PackageModuleTrees};
use crate::domain::manifests::collections::manifests::analyzed_source::item::AnalyzedSourceItem;
use crate::domain::manifests::collections::manifests::file_package::item::FilePackageItem;
use crate::domain::manifests::collections::manifests::manifest_diagnostic::item::ManifestDiagnosticItem;
use crate::domain::manifests::collections::manifests::package_dependency::item::PackageDependencyItem;
use crate::domain::manifests::collections::manifests::source_dependency::item::SourceDependencyItem;
use crate::domain::manifests::collections::manifests::workspace_member::item::WorkspaceMemberItem;
use crate::domain::manifests::interface::ManifestsServicePort;
use crate::domain::module_tree::types::ModuleSegmentSet;
use crate::domain::package_index::interface::PackageIndexServicePort as PackageIndex;
use crate::domain::package_index::types::{IndexedProject, ListIndex};
use crate::domain::packages::constants::{CONFIGURATION, LEGACY_CONFIGURATION};
use crate::domain::packages::interface::PackagesServicePort as ReadPackages;
use crate::domain::packages::types::{Located, PackageRefusal, Packages};
use crate::domain::paths::interface::PathsServicePort as Paths;
use crate::domain::paths::types::{
    DirectoryEntries, EntryName, FileText, Height, Look, ManifestSupply, PathLinking, RepoPath,
    Section, Settlement,
};
use crate::domain::rust_targets::types::Package;
use crate::domain::rust_targets::types::{Manifest as TargetManifest, Pattern, WrittenPath};
use crate::domain::workspaces::types::{Looking, Reason, SegmentMatch, WorkspaceConfiguration};
use crate::outbound::conditions::interface::ConditionsOutboundPort;
use crate::outbound::job_scheduling::interface::JobSchedulingOutboundPort;
use crate::outbound::manifest::interface::ManifestOutboundPort;
use crate::outbound::notes::errors::NotesError;
use crate::outbound::notes::interface::NotesOutboundPort;
use crate::outbound::pattern_matching::interface::PatternMatchingOutboundPort;
use crate::outbound::repository::interface::RepositoryOutboundPort;
use crate::types::{RustManifests, RustPoint, RustProjectAdapters, RustProjectInputs};
use core::marker::PhantomData;
use ryo_language::AbsenceCause;
use ryo_language::AnalyzedSource;
use ryo_language::CatalogMembership;
use ryo_language::Count;
use ryo_language::CountName;
use ryo_language::FilePackage;
use ryo_language::Instruments;
use ryo_language::ManifestDiagnostic;
use ryo_language::MeasurementCount;
use ryo_language::ModuleIdentity;
use ryo_language::PackageDependency;
use ryo_language::PointName;
use ryo_language::ProjectNamespaceMembership;
use ryo_language::Relation;
use ryo_language::RelationsItem;
use ryo_language::RowsServicePort as Rows;
use ryo_language::SourceDependency;
use ryo_language::WorkspaceMember;
use ryo_language::author::concepts::project_context::interface::ProjectContextServicePort;
use ryo_language::author::types::ByteSlice;
use ryo_language::author::types::DependencyFingerprint;
use ryo_language::author::types::EntryObservation;
use ryo_language::author::types::FilePath;
use ryo_language::author::types::ManifestName;
use ryo_language::author::types::ObservedEntries;
use ryo_language::author::types::PrimaryFileRole;
use ryo_language::author::types::ProjectDependency;
use ryo_language::author::types::ProjectDependencyState;
use ryo_language::author::types::Repository;
use ryo_language::author::types::RootPath;
use ryo_language::author::types::SourcePath;
use ryo_language::author::types::ToolMessage;
use ryo_language::connection::concepts::manifest::interface::ManifestReader;
use ryo_language::connection::concepts::manifest::interface::ManifestServicePort;
use ryo_language::connection::concepts::manifest::types::ManifestFile;
use ryo_language::connection::concepts::manifest::types::ManifestSelection;
use ryo_language::connection::concepts::manifest::types::ProjectRequest;
use ryo_language::connection::concepts::manifest::types::Refused;
use ryo_language::connection::concepts::manifest::types::Resolved;
use ryo_language::connection::concepts::manifest::types::Support;
use ryo_language::connection::concepts::manifest_item::interface::ManifestRoute;
use ryo_language::connection::concepts::project_rows::types::ProjectFileRows;
use ryo_language::connection::errors::ProjectError;
use ryo_language::project::concepts::linked::interface::ManifestPlan;
use ryo_language::project::concepts::project_entry::interface::ProjectEntrySource;
use ryo_language::project::concepts::provider::interface::PerFileHandle;
use ryo_language::project::concepts::provider::interface::ProviderServicePort;
use ryo_language::project::concepts::provider::types::NoPerFileReader as NoPerFileProject;
use std::collections::BTreeMap;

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

/// Parsed Cargo configuration target directory alongside its directory height.
struct ParsedConfiguration {
    /// Directory height above the queried manifest directory.
    height: Height,
    /// Target directory written in the configuration, when present.
    target_dir: Section<WrittenPath>,
}

/// `project`, implementing `ryo_language::project::concepts::provider::interface::ProviderServicePort`.
#[derive(Debug)]
pub(super) struct ProjectUseCaseImpl<E, A, L> {
    /// Injected collaborator environment.
    env: E,
    /// External jobs, parsing, repository and recording.
    adapters: A,
    /// Number the resolved package model independently of how the environment reads it.
    /// This worker consumes the gathered paths without retaining the repository ports.
    listing: L,
}

impl<
    Indexer,
    Reader,
    PathsImpl,
    LinksImpl,
    Platforms,
    Context,
    Roles,
    Manifest,
    Matching,
    Scheduler,
    Conditions,
    Notes,
    Kit,
    Open,
    Repo,
    L,
>
    ProjectUseCaseImpl<
        RustProjectInputs<Indexer, Reader, PathsImpl, LinksImpl, Platforms, Context, Roles>,
        RustProjectAdapters<Manifest, Matching, Scheduler, Conditions, Notes, Kit, Open>,
        L,
    >
where
    L: LinkState,
    Indexer: PackageIndex + Send + Sync,
    Reader: ReadPackages + Send + Sync,
    PathsImpl: Paths + Send + Sync,
    LinksImpl: Links + Send + Sync,
    Platforms: Batch + Send + Sync,
    Context: ProjectContextServicePort + Send + Sync,
    Roles: ManifestsServicePort + Send + Sync,
    Manifest: ManifestOutboundPort,
    Matching: PatternMatchingOutboundPort,
    Scheduler: JobSchedulingOutboundPort,
    Conditions: ConditionsOutboundPort,
    Notes: NotesOutboundPort,
    Kit: Instruments,
    Open: Fn(&RootPath) -> Repo + Send + Sync,
    Repo: RepositoryOutboundPort,
{
    /// Constructs `project` over its injected environment `env`.
    #[must_use = "discarding the returned value drops computed data"]
    pub(super) const fn new(
        env: RustProjectInputs<Indexer, Reader, PathsImpl, LinksImpl, Platforms, Context, Roles>,
        adapters: RustProjectAdapters<Manifest, Matching, Scheduler, Conditions, Notes, Kit, Open>,
        listing: L,
    ) -> Self {
        Self {
            env,
            adapters,
            listing,
        }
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
        let notes = &self.adapters.notes;
        let links = &self.env.links;
        let begin = || {
            self.adapters
                .instruments
                .enter(PointName::from(RustPoint::ProjectSpread))
        };
        let finish = |start, count: Count| {
            self.adapters.instruments.leave(
                start,
                &[MeasurementCount {
                    name: CountName::from(COUNT_JOBS),
                    value: u64::try_from(usize::from(count)).unwrap_or(u64::MAX).into(),
                }],
            );
        };
        let declared_start = begin();
        let declared = Scheduler::Bound::from((
            self.adapters.scheduler.as_ref(),
            |_: Count, raw: &ByteSlice<'_>| {
                if <&[u8]>::from(*raw).is_empty() {
                    return Ok(None);
                }
                let note = notes.note_in(*raw)?;
                Ok(Some(links.declared_in(&note)))
            },
        ))
        .run(request.notes)
        .0;
        finish(declared_start, Count::from(request.notes.len()));
        let declared = declared
            .into_iter()
            .collect::<Result<Vec<_>, NotesError>>()?;
        let externs = links.externs_in(packages);
        let names: ModuleSegmentSet = declared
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
        let facts_start = begin();
        let facts = Scheduler::Bound::from((
            self.adapters.scheduler.as_ref(),
            |_: Count, raw: &ByteSlice<'_>| {
                if <&[u8]>::from(*raw).is_empty() {
                    return Ok(None);
                }
                let note = notes.note_in(*raw)?;
                Ok(Some(links.facts_in(&note, &names)))
            },
        ))
        .run(request.notes)
        .0;
        finish(facts_start, Count::from(request.notes.len()));
        let facts = facts.into_iter().collect::<Result<Vec<_>, NotesError>>()?;
        drop(names);
        let run = LinkRun {
            kept,
            files: request.files,
            facts: &facts,
        };
        let drawn_start = begin();
        let drawn = Scheduler::Bound::from((
            self.adapters.scheduler.as_ref(),
            |_: Count, package: &Package| links.draw(run, package),
        ))
        .run(&owners.directories)
        .0;
        finish(drawn_start, Count::from(owners.directories.len()));
        let trees: PackageModuleTrees = drawn
            .into_iter()
            .map(|each| (each.directory, each.trees))
            .collect();
        let examined_start = begin();
        let examined = Scheduler::Bound::from((
            self.adapters.scheduler.as_ref(),
            |at: Count, file: &FilePath| {
                links.examine(
                    run,
                    owners,
                    &trees,
                    &externs,
                    ListIndex(usize::from(at)),
                    file,
                )
            },
        ))
        .run(request.files)
        .0;
        finish(examined_start, Count::from(request.files.len()));
        let gaps = self.env.links.gaps_in(&trees);
        drop(trees);
        drop(externs);
        Ok(links.merged(run, gaps, FileExaminations(examined)))
    }

    /// Reads packages either from disk or from a host-supplied file list.
    fn packages_in(
        &self,
        given: &Section<&[FilePath]>,
        root: &RootPath,
        supplied: &[ManifestFile],
        consulted: &mut Vec<ConsultedRead>,
    ) -> Packages {
        let repository = (self.adapters.open_repository)(root);
        let paths = self.env.package_reader.candidates(supplied);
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
        let mut refused_configs = Vec::new();
        loop {
            let mut packages = self.env.package_reader.read(&paths, &mut looking);
            if self.env.package_reader.settled(&looking) == Settlement::Settled {
                if !refused_configs.is_empty() {
                    packages.refused.extend(refused_configs);
                    packages.refused.sort();
                    packages.refused.dedup();
                }
                return packages;
            }
            for path in self.env.paths.pending(&mut looking.manifests) {
                let text = match given {
                    Section::Present(_) => Section::Absent,
                    Section::Absent => {
                        let read = repository.text(&path);
                        record_consulted(&path, &read, consulted);
                        read
                    }
                };
                let value = Option::from(self.env.paths.present(text))
                    .ok_or_else(|| Reason(path.0.clone()))
                    .and_then(|content| self.parsed(&content));
                let _old = looking.manifests.seen.insert(path, value);
            }
            for directory in self.env.paths.pending(&mut looking.directories) {
                let value = match given {
                    Section::Present(files) => {
                        self.env.paths.entries_among(files, supplied, &directory)
                    }
                    Section::Absent => DirectoryEntries(repository.entries(&directory).0),
                };
                let _old = looking.directories.seen.insert(directory, value);
            }
            self.fulfil_matches(&mut looking);
            for directory in self.env.paths.pending(&mut looking.configurations) {
                let value = match given {
                    Section::Present(_) => Vec::new(),
                    Section::Absent => {
                        let legacy = repository
                            .above(&directory, &EntryName(LEGACY_CONFIGURATION.into()))
                            .0;
                        let current = repository
                            .above(&directory, &EntryName(CONFIGURATION.into()))
                            .0;
                        legacy
                            .into_iter()
                            .zip(current)
                            .filter_map(|(old, modern)| {
                                let Section::Present(parsed) = self.read_configuration_entry(
                                    &directory,
                                    old,
                                    modern,
                                    consulted,
                                    &mut refused_configs,
                                ) else {
                                    return None;
                                };
                                Some(WorkspaceConfiguration {
                                    target_dir: match &parsed.target_dir {
                                        Section::Present(written) => Section::Present(
                                            repository.placed(&directory, parsed.height, written),
                                        ),
                                        Section::Absent => Section::Absent,
                                    },
                                })
                            })
                            .collect()
                    }
                };
                let _old = looking.configurations.seen.insert(directory, value);
            }
            if !looking.platforms.wanted.is_empty() {
                for platform in self.env.platforms.pending(&mut looking.platforms) {
                    let value = self.adapters.conditions.show(&platform);
                    let _old = looking.platforms.seen.insert(platform, value);
                }
            }
        }
    }

    /// Evaluates every pending `(pattern, name)` match, compiling each distinct glob pattern once
    /// per wave and propagating invalid-pattern errors into `looking.matches.seen`.
    fn fulfil_matches(&self, looking: &mut Looking) {
        let wanted = std::mem::take(&mut looking.matches.wanted);
        let mut by_pattern: BTreeMap<Pattern, Vec<SegmentMatch>> = BTreeMap::new();
        for item in wanted {
            by_pattern
                .entry(item.pattern.clone())
                .or_default()
                .push(item);
        }
        for (pattern, group) in by_pattern {
            if let [single] = group.as_slice() {
                let outcome = self
                    .adapters
                    .matching
                    .matches(&pattern, &single.name)
                    .map_err(|error| Reason(error.to_string().into()));
                drop(looking.matches.seen.insert(single.clone(), outcome));
                continue;
            }
            let names: Vec<&EntryName> = group.iter().map(|item| &item.name).collect();
            match self.adapters.matching.match_batch(&pattern, &names) {
                Ok(outcomes) => {
                    for (item, outcome) in group.into_iter().zip(outcomes.0) {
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
        self.adapters
            .manifest
            .read(text)
            .map_err(|error| Reason(error.to_string().into()))
    }

    /// Selects `.cargo/config` over `.cargo/config.toml` at one directory height, recording
    /// consulted paths and parsing configuration errors through the bound manifest parser.
    fn read_configuration_entry(
        &self,
        directory: &RepoPath,
        old: Look,
        modern: Look,
        consulted: &mut Vec<ConsultedRead>,
        refused: &mut Vec<PackageRefusal>,
    ) -> Section<ParsedConfiguration> {
        let (look, name) = if matches!(old.text, Section::Present(_)) {
            (old, LEGACY_CONFIGURATION)
        } else {
            consulted.push(ConsultedRead {
                path: self.env.paths.found_above(
                    directory,
                    old.height,
                    &EntryName(LEGACY_CONFIGURATION.into()),
                ),
                state: ProjectDependencyState::Missing,
            });
            (modern, CONFIGURATION)
        };
        let config_path =
            self.env
                .paths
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
            return Section::Absent;
        };
        let config = match self.adapters.manifest.configuration(text) {
            Ok(parsed) => parsed,
            Err(error) => {
                refused.push(PackageRefusal {
                    manifest: config_path,
                    reason: Reason(error.to_string().into()),
                });
                return Section::Absent;
            }
        };
        Section::Present(ParsedConfiguration {
            height: look.height,
            target_dir: config.target_dir,
        })
    }
}

/// Records one repository read's fingerprint (or missing state) into `consulted`.
fn record_consulted(path: &RepoPath, read: &Section<FileText>, consulted: &mut Vec<ConsultedRead>) {
    let state = match read {
        Section::Present(content) => ProjectDependencyState::Present(fingerprint_bytes(content)),
        Section::Absent => ProjectDependencyState::Missing,
    };
    consulted.push(ConsultedRead {
        path: path.clone(),
        state,
    });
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

impl<
    Indexer,
    Reader,
    PathsImpl,
    LinksImpl,
    Platforms,
    Context,
    Roles,
    Manifest,
    Matching,
    Scheduler,
    Conditions,
    Notes,
    Kit,
    Open,
    Repo,
    L,
> ProviderServicePort
    for ProjectUseCaseImpl<
        RustProjectInputs<Indexer, Reader, PathsImpl, LinksImpl, Platforms, Context, Roles>,
        RustProjectAdapters<Manifest, Matching, Scheduler, Conditions, Notes, Kit, Open>,
        L,
    >
where
    L: LinkState,
    Indexer: PackageIndex + Send + Sync,
    Reader: ReadPackages + Send + Sync,
    PathsImpl: Paths + Send + Sync,
    LinksImpl: Links + Send + Sync,
    Platforms: Batch + Send + Sync,
    Context: ProjectContextServicePort + Send + Sync,
    Roles: ManifestsServicePort + Send + Sync,
    Manifest: ManifestOutboundPort,
    Matching: PatternMatchingOutboundPort,
    Scheduler: JobSchedulingOutboundPort,
    Conditions: ConditionsOutboundPort,
    Notes: NotesOutboundPort,
    Kit: Instruments,
    Open: Fn(&RootPath) -> Repo + Send + Sync,
    Repo: RepositoryOutboundPort,
{
    type Derived = Linked;
    type PerFile = NoPerFileProject;

    fn per_file(&self) -> PerFileHandle<'_, Self::PerFile> {
        PerFileHandle::Unsupported
    }

    fn manifests(&self) -> &'static [ManifestName] {
        self.env.manifest_roles.names()
    }

    fn primary_role(&self, path: SourcePath<'_>) -> PrimaryFileRole {
        self.adapters.instruments.measure(
            PointName::from(concat!(
                module_path!(),
                stringify!(::),
                // Preserve the published clock ID across implementation renames.
                stringify!(ProjectContract.primary_role)
            )),
            || self.env.manifest_roles.primary_role(path),
        )
    }

    fn entry_source(&self) -> ProjectEntrySource<'_, Self> {
        ProjectEntrySource::Absent
    }

    fn receipt<'a>(&'a self, observed: &'a ObservedEntries) -> &'a [EntryObservation] {
        self.env.context.receipt(observed)
    }

    fn resolve(&self, request: &ProjectRequest<'_>) -> Result<Resolved<Linked>, ProjectError> {
        let receipt = self.receipt(request.observed_entries).to_vec();
        if self.env.paths.supply_of(request.manifests) == ManifestSupply::NoManifest {
            return Ok(Resolved {
                observed_entries: receipt,
                refused: Vec::new(),
                unlisted: Vec::new(),
                consulted: Vec::new(),
                derived: Linked::default(),
            });
        }
        // Binary searches and link positions must refer to the same inventory.
        if !request
            .files
            .is_sorted_by(|left, right| left.as_ref() < right.as_ref())
        {
            return Err(ProjectError::Context {
                reason: ToolMessage::from(UNORDERED_PROJECT.to_owned()),
            });
        }
        let link = self.env.paths.linking_of(request.wanted) == PathLinking::Asked;
        if link && request.files.len() != request.notes.len() {
            return Err(ProjectError::Context {
                reason: ToolMessage::from(UNPAIRED_NOTES.to_owned()),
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
        let place = request.wanted.contains(&Relation::FilePackage);
        let mut derived = Linked::default();
        // The PackageIndexBuilder.build measurement covers both consumers. A joint request
        // borrows the index for linking before handing it to placement, so it records one build.
        if link || place {
            let index = self
                .env
                .indexer
                .build(request.files, &packages.outputs, &packages.roots);
            if link {
                derived = self.linked(request, &packages, &index)?;
            }
            if place {
                derived.placement = self.env.links.packaged_in(request.files, index).0;
            }
        }
        // Every resolution needs the unlisted suffix. Gather its names once under project
        // resolution. LinkStateService.located_of measures only numbering and runs once per
        // request that needs IDs, regardless of how many relation readers consume them.
        let names = self.env.package_reader.named_manifests(&packages);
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
                        Relation::WorkspaceMember | Relation::PackageDependency
                    )
                })
            {
                self.listing.located_of(request.files, names, packages)
            } else {
                Located {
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
        Worker: ManifestServicePort,
    {
        Support::from(PhantomData::<(PackageDependencyItem, Worker)>)
    }

    fn workspace_member<Worker>(&self) -> Support<ManifestReader<WorkspaceMember, Linked, Worker>>
    where
        Worker: ManifestServicePort,
    {
        Support::from(PhantomData::<(WorkspaceMemberItem, Worker)>)
    }

    fn source_dependency<Worker>(&self) -> Support<ManifestReader<SourceDependency, Linked, Worker>>
    where
        Worker: ManifestServicePort,
    {
        Support::from(PhantomData::<(SourceDependencyItem, Worker)>)
    }

    fn manifest_diagnostic<Worker>(
        &self,
    ) -> Support<ManifestReader<ManifestDiagnostic, Linked, Worker>>
    where
        Worker: ManifestServicePort,
    {
        Support::from(PhantomData::<(ManifestDiagnosticItem, Worker)>)
    }

    fn module_identity<Worker>(&self) -> Support<ManifestReader<ModuleIdentity, Linked, Worker>>
    where
        Worker: ManifestServicePort,
    {
        Support::from(AbsenceCause::NotYetRead)
    }

    fn project_namespace_membership<Worker>(
        &self,
    ) -> Support<ManifestReader<ProjectNamespaceMembership, Linked, Worker>>
    where
        Worker: ManifestServicePort,
    {
        Support::from(AbsenceCause::NotYetRead)
    }

    fn file_package<Worker>(&self) -> Support<ManifestReader<FilePackage, Linked, Worker>>
    where
        Worker: ManifestServicePort,
    {
        Support::from(PhantomData::<(FilePackageItem, Worker)>)
    }

    fn analyzed_source<Worker>(&self) -> Support<ManifestReader<AnalyzedSource, Linked, Worker>>
    where
        Worker: ManifestServicePort,
    {
        Support::from(PhantomData::<(AnalyzedSourceItem, Worker)>)
    }
}

impl<R: RelationsItem, D, I> ManifestRoute<R, D, I> for RustManifests
where
    CatalogMembership: From<[R; 0]>,
    ProjectFileRows: Rows<R::Row>,
{
    const ROUTE: ManifestSelection<ManifestReader<R, D, I>> = ManifestSelection::Registered;
}

impl<P, I: ManifestServicePort> ManifestPlan<P, I> for RustManifests
where
    P: ProviderServicePort<Derived = Linked, PerFile = NoPerFileProject>,
{
    type AnalyzedSource = AnalyzedSourceItem;
    type FilePackage = FilePackageItem;
    type ManifestDiagnostic = ManifestDiagnosticItem;
    type ModuleIdentity = Self;
    type PackageDependency = PackageDependencyItem;
    type ProjectNamespaceMembership = Self;
    type SourceDependency = SourceDependencyItem;
    type WorkspaceMember = WorkspaceMemberItem;
}
