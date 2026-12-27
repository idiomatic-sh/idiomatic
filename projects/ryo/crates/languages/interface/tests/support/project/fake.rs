//! Local `ProjectUseCase` doubles and `RowWriter` sink for `ryo_language` contract suites.
use crate::subject::author::concepts::symbol_table::types::Symbols;
use crate::subject::author::types::{
    Bytes, DependencyFingerprint, EntryObservation, FilePath, ManifestName, ObservedEntries,
    ObservedEntryState, PrimaryFileRole, ProjectDependency, ProjectDependencyState, ProjectEntries,
    SourcePath, ToolMessage,
};
use crate::subject::connection::concepts::manifest::interface::ManifestReader;
use crate::subject::connection::concepts::manifest::types::{
    ProjectRequest, Refused, Resolved, Support,
};
use crate::subject::connection::errors::ProjectError;
use crate::subject::project::concepts::provider::interface::ProviderServicePort as ProjectUseCase;
use core::marker::PhantomData;
use ryo_language::connection::concepts::manifest::interface::ManifestServicePort;
use ryo_language::connection::concepts::manifest::types::PerFileSupport;
use ryo_language::connection::concepts::project_rows::types::ProjectFileRows;
use ryo_language::project::concepts::project_entry::interface::{
    ManifestModel, ProjectEntrySource,
};
use ryo_language::project::concepts::provider::interface::PerFileHandle;
use ryo_language::project::concepts::provider::interface::PerFileServicePort as PerFileProject;
use ryo_relations::catalog::schema::{WorkspaceMember, WorkspaceMemberRow};
use ryo_relations::catalog::types::Relation;
use ryo_relations::cells::types::FileId;
use ryo_relations::row_writer::types::{Missing, ReportText};
use ryo_relations::rows::interface::RowsServicePort as Rows;
use ryo_relations::terms::types::AbsenceCause;
use std::sync::{Arc, RwLock};

/// Manifest basename recognized by `FixtureProject`.
pub(crate) const FIXTURE_MANIFEST: ManifestName = ManifestName::literal(b"fixture.toml");

/// Manifest basename recognized by secondary `FixtureProject`.
const SECOND_MANIFEST: ManifestName = ManifestName::literal(b"second.toml");

/// Derived workspace member entry produced by `FixtureProject::resolve`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct MemberPair {
    /// Workspace manifest file id.
    workspace: FileId,
    /// Member package file id.
    package: FileId,
    /// Optional partial evidence message.
    partial: Option<String>,
}

/// Declared manifest reader item for `WorkspaceMember`.
struct FixtureMembers;

#[derive(Clone, Default)]
pub(crate) struct MemberPairs(pub(crate) Vec<MemberPair>);

ryo_language::reads! {
    FixtureMembers => WorkspaceMember, manifests(MemberPairs) |input, _symbols|
    model pairs: &[MemberPair] = (ManifestModel::Present(input.derived.0.as_slice())) {
        each (pairs.iter()) as pair {
            row {
                workspace: value(pair.workspace),
                package: value(pair.package),
            }
            when pair_partial(pair) {
                Some(message) => {
                    partial_at pair.package, message => Missing::Any;
                }
                None => {}
            }
        }
    }
}

/// Borrows the optional partial message from `pair` for `reads!` `when` matching.
fn pair_partial(pair: &MemberPair) -> Option<&str> {
    pair.partial.as_deref()
}

macro_rules! project_skip_workspace_member {
    (
        syntax { $( $syntax:tt )* }
        manifest { $( $variant:ident $module:ident $row:ident $column:ident ; )* }
        engine { $( $engine:tt )* }
    ) => {
        $( project_skip_workspace_member!(@one $module $variant); )*
    };
    (@one workspace_member WorkspaceMember) => {};
    (@one $module:ident $variant:ident) => {
        fn $module<Worker>(&self) -> Support<ManifestReader<::ryo_relations::catalog::schema::$variant, Self::Derived, Worker>> where Worker: ManifestServicePort {
            Support::from(AbsenceCause::NoManifests)
        }
    };
}

/// Configurable behavior for `FixtureProject::resolve`.
#[derive(Clone, Debug, Default)]
pub(crate) enum ProjectMode {
    /// Normal resolution: `"bad"` manifests are refused, `"ok"` emits rows, `"partial"` emits partial evidence.
    #[default]
    Normal,
    /// Return a hard `ProjectError::Manifest` stopping the project run.
    FailManifest,
    /// Report an unlisted manifest path to test cross-language conflict checks.
    Unlisted(FilePath),
    /// Return a mutated observation receipt that differs from the engine's batch.
    MutateReceipt,
}

/// Local `ProjectUseCase` double recording received per-language notes and resolving manifests.
#[derive(Clone, Default)]
pub(crate) struct FixtureProject {
    /// Manifest basename recognized by this double.
    manifest_name: Option<ManifestName>,
    /// Resolution mode controlling normal, refused, unlisted, or error outcomes.
    mode: ProjectMode,
    /// Observed note slices passed to `resolve`, for asserting per-language note isolation.
    seen_notes: Arc<RwLock<Vec<Vec<u8>>>>,
    /// Package file id offset distinguishing multiple linked languages.
    package_base: u32,
}

impl FixtureProject {
    /// Creates a primary `FixtureProject` recognizing `fixture.toml`.
    pub(crate) fn primary(mode: ProjectMode) -> Self {
        Self {
            manifest_name: Some(FIXTURE_MANIFEST),
            mode,
            seen_notes: Arc::new(RwLock::new(Vec::new())),
            package_base: 10_u32,
        }
    }

    /// Creates a secondary `FixtureProject` recognizing `second.toml`.
    pub(crate) fn secondary(mode: ProjectMode) -> Self {
        Self {
            manifest_name: Some(SECOND_MANIFEST),
            mode,
            seen_notes: Arc::new(RwLock::new(Vec::new())),
            package_base: 20_u32,
        }
    }

    /// Returns a shared handle to the notes observed during `resolve`.
    pub(crate) fn notes_log(&self) -> Arc<RwLock<Vec<Vec<u8>>>> {
        Arc::clone(&self.seen_notes)
    }
}

impl PerFileProject for FixtureProject {
    const SUPPORT: PerFileSupport = PerFileSupport::Supported;
    const RELATIONS: &'static [Relation] = &[Relation::WorkspaceMember];

    fn file_entries(
        &self,
        _request: &ProjectRequest<'_>,
        file: FileId,
        _bytes: &Bytes,
        out: &mut ProjectEntries,
    ) {
        out.0.push(FilePath::from(format!(
            "file-entry-{}.toml",
            u32::from(file)
        )));
    }

    fn file_rows(
        &self,
        request: &ProjectRequest<'_>,
        file: FileId,
        _bytes: &Bytes,
        _observed: &ObservedEntries,
        _symbols: &mut Symbols,
        rows: &mut ProjectFileRows,
    ) -> Result<Resolved, ProjectError> {
        Rows::<WorkspaceMemberRow>::write(
            rows,
            WorkspaceMemberRow {
                workspace: file,
                package: FileId::from(self.package_base),
            },
        );
        Ok(Resolved {
            observed_entries: request.observed_entries.as_ref().to_vec(),
            ..Resolved::empty()
        })
    }
}

impl ProjectUseCase for FixtureProject {
    type Derived = MemberPairs;
    type PerFile = Self;

    fn receipt<'a>(&'a self, observed: &'a ObservedEntries) -> &'a [EntryObservation] {
        observed.as_ref()
    }

    fn per_file(&self) -> PerFileHandle<'_, Self::PerFile> {
        PerFileHandle::Supported(self)
    }

    fn manifests(&self) -> &'static [ManifestName] {
        match self.manifest_name {
            Some(name) if name == SECOND_MANIFEST => &[SECOND_MANIFEST],
            _ => &[FIXTURE_MANIFEST],
        }
    }

    fn primary_role(&self, path: SourcePath<'_>) -> PrimaryFileRole {
        let basename = path.as_ref().rsplit('/').next().unwrap_or(path.as_ref());
        if self
            .manifests()
            .iter()
            .any(|&name| <&str>::from(name) == basename)
        {
            PrimaryFileRole::Configuration
        } else {
            PrimaryFileRole::Source
        }
    }

    fn entry_source(&self) -> ProjectEntrySource<'_, Self> {
        ProjectEntrySource::Provider(self, |project, _request, out| {
            let manifest = project.manifests()[0];
            out.0
                .push(FilePath::from(<&str>::from(manifest).to_owned()));
            out.0.push(FilePath::from("shared-entry.lock".to_owned()));
        })
    }

    fn resolve(
        &self,
        request: &ProjectRequest<'_>,
    ) -> Result<Resolved<Self::Derived>, ProjectError> {
        {
            let mut log = self.seen_notes.write().expect("lock seen notes");
            log.clear();
            for note in request.notes {
                log.push(<&[u8]>::from(*note).to_vec());
            }
        }
        match &self.mode {
            ProjectMode::FailManifest => {
                return Err(ProjectError::Manifest {
                    reason: ToolMessage::from("forced manifest failure".to_owned()),
                });
            }
            ProjectMode::MutateReceipt => {
                return Ok(Resolved {
                    refused: Vec::new(),
                    unlisted: Vec::new(),
                    consulted: Vec::new(),
                    observed_entries: vec![EntryObservation {
                        path: FilePath::from("tampered.toml".to_owned()),
                        state: ObservedEntryState::File,
                    }],
                    derived: MemberPairs::default(),
                });
            }
            ProjectMode::Unlisted(path) => {
                return Ok(Resolved {
                    refused: Vec::new(),
                    unlisted: vec![path.clone()],
                    consulted: Vec::new(),
                    observed_entries: request.observed_entries.as_ref().to_vec(),
                    derived: MemberPairs::default(),
                });
            }
            ProjectMode::Normal => {}
        }

        let target_manifest = <&str>::from(self.manifests()[0]);
        let mut refused = Vec::new();
        let mut derived = Vec::new();
        let mut consulted = Vec::new();
        for (index, manifest) in request.manifests.iter().enumerate() {
            let basename = manifest
                .path
                .as_ref()
                .rsplit('/')
                .next()
                .unwrap_or(manifest.path.as_ref());
            if basename != target_manifest {
                continue;
            }
            consulted.push(ProjectDependency {
                path: manifest.path.clone(),
                state: ProjectDependencyState::Present(DependencyFingerprint::from(
                    u128::try_from(index + 1_usize).unwrap_or(1_u128),
                )),
            });
            if manifest.text.as_ref() == "bad" {
                refused.push(Refused {
                    path: manifest.path.clone(),
                    reason: ToolMessage::from("malformed manifest".to_owned()),
                });
            } else {
                let offset = u32::try_from(index).unwrap_or(0_u32);
                let partial =
                    (manifest.text.as_ref() == "partial").then(|| "partial member list".to_owned());
                derived.push(MemberPair {
                    workspace: FileId::from(offset),
                    package: FileId::from(self.package_base + offset),
                    partial,
                });
            }
        }
        Ok(Resolved {
            refused,
            unlisted: Vec::new(),
            consulted,
            observed_entries: request.observed_entries.as_ref().to_vec(),
            derived: MemberPairs(derived),
        })
    }

    fn workspace_member<Worker>(
        &self,
    ) -> Support<ManifestReader<WorkspaceMember, Self::Derived, Worker>>
    where
        Worker: ManifestServicePort,
    {
        Support::from(PhantomData::<(FixtureMembers, _)>)
    }

    ryo_relations::each_relation!(project_skip_workspace_member);
}

/// Concrete `RowWriter` sink collecting `WorkspaceMemberRow` rows and partial reports.
#[derive(Default)]
pub(crate) struct ProjectRowSink {
    /// Written `WorkspaceMemberRow` entries in emission order.
    members: Vec<WorkspaceMemberRow>,
    /// File-qualified partial reports recorded on `WorkspaceMemberRow`.
    partial_files: Vec<(FileId, String, Missing)>,
}

impl ProjectRowSink {
    /// Borrows all written `WorkspaceMemberRow` entries in emission order.
    pub(crate) fn members(&self) -> &[WorkspaceMemberRow] {
        &self.members
    }

    /// Borrows all recorded file-qualified partial reports.
    pub(crate) fn partial_files(&self) -> &[(FileId, String, Missing)] {
        &self.partial_files
    }
}

macro_rules! sink_impls {
    ( $( $group:ident { $( $variant:ident $module:ident $row:ident $column:ident ; )* } )* ) => {
        $( $( sink_impls!(@one $module $row); )* )*
    };
    (@one workspace_member WorkspaceMemberRow) => {
        impl Rows<WorkspaceMemberRow> for ProjectRowSink {
            fn write(&mut self, row: WorkspaceMemberRow) {
                self.members.push(row);
            }
            fn partial(&mut self, report: ReportText<'_>, missing: Missing) {
                self.partial_files.push((
                    FileId::NO_FILE,
                    <&str>::from(report).to_owned(),
                    missing,
                ));
            }
            fn partial_at(&mut self, file: FileId, report: ReportText<'_>, missing: Missing) {
                self.partial_files.push((
                    file,
                    <&str>::from(report).to_owned(),
                    missing,
                ));
            }
        }
    };
    (@one $module:ident $row:ident) => {
        impl Rows<::ryo_relations::catalog::schema::$row> for ProjectRowSink {
            fn write(&mut self, _: ::ryo_relations::catalog::schema::$row) {}
            fn partial(&mut self, _: ReportText<'_>, _: Missing) {}
            fn partial_at(&mut self, _: FileId, _: ReportText<'_>, _: Missing) {}
        }
    };
}

ryo_relations::each_relation!(sink_impls);

/// Rows from the two readable fixture manifests, in link order.
pub(crate) fn expected_members() -> [WorkspaceMemberRow; 2] {
    [
        WorkspaceMemberRow {
            workspace: FileId::from(1_u32),
            package: FileId::from(11_u32),
        },
        WorkspaceMemberRow {
            workspace: FileId::from(2_u32),
            package: FileId::from(22_u32),
        },
    ]
}
