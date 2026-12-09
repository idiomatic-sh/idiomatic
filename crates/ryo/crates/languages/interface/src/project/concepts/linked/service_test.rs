//! Unit tests for `LinkedProject` and `ProjectEngine`.

use super::types::LinkedProject;
use crate::author::concepts::symbol_table::types::Symbols;
use crate::author::types::{
    Bytes, FilePath, GivenProjectInventory, ManifestName, ObservedEntries, PrimaryFileRole,
    ProjectEntries, ProjectSearchScope, Repository, RootPath, SourcePath, ToolMessage,
};
use crate::connection::concepts::manifest::interface::ProjectEngine as _;
use crate::connection::concepts::manifest::types::{
    ManifestReader, ProjectRequest, Refused, Resolved, Support,
};
use crate::connection::concepts::project_rows::types::ProjectFileRows;
use crate::connection::errors::ProjectError;
use crate::connection::types::Coverage;
use crate::project::interface::ProjectUseCase;
use crate::project::service::{absent, reads_manifests};
use instrumentation::Off;
use ryo_relations::workspace_member::{WorkspaceMember, WorkspaceMemberRow};
use ryo_relations::{
    AbsenceCause, FileId, Missing, Relation, ReportText, RowKind, RowWriter, Rows,
};

#[derive(Clone, Copy)]
struct MemberPair {
    workspace: FileId,
    package: FileId,
}

struct MembersReader;

crate::reads! {
    MembersReader => WorkspaceMember, manifests(Vec<MemberPair>) |input, _symbols|
    model pairs: &[MemberPair] = (Some(input.derived.as_slice())) {
        each (pairs.iter().copied()) as pair {
            row {
                workspace: value(pair.workspace),
                package: value(pair.package),
            }
        }
    }
}

enum ProjectMode {
    Resolve(Vec<MemberPair>, Vec<Refused>),
    FailContext,
    FailManifest,
    PerFileRows,
}

struct MockProjectUseCase {
    mode: ProjectMode,
}

macro_rules! absent_readers {
    ($($method:ident => $relation:path),* $(,)?) => {
        $(fn $method(&self) -> Support<ManifestReader<$relation, Self::Derived>> {
            absent(AbsenceCause::NoManifests)
        })*
    };
}

impl ProjectUseCase for MockProjectUseCase {
    type Derived = Vec<MemberPair>;

    fn manifests(&self) -> &'static [ManifestName] {
        static NAMES: &[ManifestName] = &[ManifestName::literal(b"pkg.cfg")];
        NAMES
    }

    fn primary_role(&self, path: SourcePath<'_>) -> PrimaryFileRole {
        if path.as_ref().ends_with("pkg.cfg") {
            PrimaryFileRole::Configuration
        } else {
            PrimaryFileRole::Source
        }
    }

    fn project_entries(&self, _request: &ProjectRequest, _out: &mut ProjectEntries) {}

    fn file_entries(
        &self,
        _request: &ProjectRequest,
        _file: FileId,
        _bytes: &Bytes,
        out: &mut ProjectEntries,
    ) {
        if matches!(self.mode, ProjectMode::PerFileRows) {
            out.0.push(FilePath::from("member.cfg".to_owned()));
        }
    }

    fn file_rows(
        &self,
        _request: &ProjectRequest,
        file: FileId,
        _bytes: &Bytes,
        _observed: &ObservedEntries,
        _symbols: &mut Symbols,
        rows: &mut impl RowWriter,
    ) -> Result<Resolved, ProjectError> {
        if matches!(self.mode, ProjectMode::PerFileRows) {
            Rows::<WorkspaceMemberRow>::write(
                rows,
                WorkspaceMemberRow {
                    workspace: file,
                    package: FileId::from(9_u32),
                },
            );
            Rows::<WorkspaceMemberRow>::partial_at(
                rows,
                file,
                ReportText::from("unlisted sibling"),
                Missing::Kind(RowKind::from("member")),
            );
            Ok(Resolved::default())
        } else {
            Err(ProjectError::Unsupported)
        }
    }

    fn resolve(&self, request: &ProjectRequest) -> Result<Resolved<Self::Derived>, ProjectError> {
        match &self.mode {
            ProjectMode::Resolve(pairs, refused) => Ok(Resolved {
                refused: refused.clone(),
                unlisted: Vec::new(),
                consulted: Vec::new(),
                observed_entries: request.observed_entries.as_slice().to_vec(),
                derived: pairs.clone(),
            }),
            ProjectMode::FailContext => Err(ProjectError::Context {
                reason: ToolMessage::from("missing root".to_owned()),
            }),
            ProjectMode::FailManifest => Err(ProjectError::Manifest {
                reason: ToolMessage::from("corrupt manifest".to_owned()),
            }),
            ProjectMode::PerFileRows => Ok(Resolved {
                observed_entries: request.observed_entries.as_slice().to_vec(),
                ..Resolved::default()
            }),
        }
    }

    fn workspace_member(&self) -> Support<ManifestReader<WorkspaceMember, Self::Derived>> {
        reads_manifests::<MembersReader>()
    }
    absent_readers! {
        package_dependency => ryo_relations::package_dependency::PackageDependency,
        source_dependency => ryo_relations::source_dependency::SourceDependency,
        analyzed_source => ryo_relations::analyzed_source::AnalyzedSource,
        file_package => ryo_relations::file_package::FilePackage,
        module_identity => ryo_relations::module_identity::ModuleIdentity,
        project_namespace_membership => ryo_relations::project_namespace_membership::ProjectNamespaceMembership,
        manifest_diagnostic => ryo_relations::manifest_diagnostic::ManifestDiagnostic,
    }
}

#[derive(Default)]
struct Sink {
    members: Vec<WorkspaceMemberRow>,
    partials: Vec<String>,
}

macro_rules! sink_row_arm {
    (workspace_member $($rest:tt)*) => {};
    ($module:ident item $item:ident, row { $( #[$doc:meta] )* $row:ident }, $($rest:tt)*) => {
        impl Rows<::ryo_relations::$module::$row> for Sink {
            fn write(&mut self, _: ::ryo_relations::$module::$row) {}
            fn partial(&mut self, _: ReportText<'_>, _: Missing) {}
            fn partial_at(&mut self, _: FileId, _: ReportText<'_>, _: Missing) {}
        }
    };
}

macro_rules! sink_rows_except_workspace_member {
    ( $( $group:ident { $( $variant:ident $module:ident $row:ident $column:ident ; )* } )* ) => {
        $( $( ::ryo_relations::$module!(sink_row_arm, $module); )* )*
    };
}

ryo_relations::each_relation!(sink_rows_except_workspace_member);

impl Rows<WorkspaceMemberRow> for Sink {
    fn write(&mut self, row: WorkspaceMemberRow) {
        self.members.push(row);
    }
    fn partial(&mut self, report: ReportText<'_>, _: Missing) {
        self.partials.push(<&str>::from(report).to_owned());
    }
    fn partial_at(&mut self, file: FileId, report: ReportText<'_>, missing: Missing) {
        self.partials.push(format!(
            "{}:{}:{:?}",
            u32::from(file),
            <&str>::from(report),
            missing
        ));
    }
}

fn sample_request() -> ProjectRequest {
    ProjectRequest {
        root: RootPath::from("/repo".to_owned()),
        repository: Repository::Given,
        search_scope: ProjectSearchScope::Undeclared,
        given_inventory: GivenProjectInventory::default(),
        observed_entries: ObservedEntries::default(),
        manifests: Vec::new(),
        files: Vec::new(),
        notes: Vec::new(),
        wanted: vec![Relation::WorkspaceMember],
    }
}

#[test]
fn resolves_empty_files_and_mixed_refusal_with_readable_rows() {
    let engine = LinkedProject::new(
        MockProjectUseCase {
            mode: ProjectMode::Resolve(
                vec![MemberPair {
                    workspace: FileId::from(0_u32),
                    package: FileId::from(1_u32),
                }],
                vec![Refused {
                    path: FilePath::from("bad/pkg.cfg".to_owned()),
                    reason: ToolMessage::from("bad syntax".to_owned()),
                }],
            ),
        },
        Off,
    );
    assert_eq!(
        engine.coverage(Relation::WorkspaceMember),
        Coverage::Answers,
        "supported manifest relation answers"
    );
    assert_eq!(
        engine.coverage(Relation::PackageDependency),
        Coverage::Absent(AbsenceCause::NoManifests),
        "absent manifest relation reports cause"
    );
    assert_eq!(
        engine.coverage(Relation::Function),
        Coverage::Elsewhere,
        "syntax relation is Elsewhere"
    );

    let request = sample_request();
    let mut symbols = Symbols::default();
    let mut sink = Sink::default();
    let resolved = engine.project(&request, &mut symbols, &mut sink);
    assert!(
        resolved.is_ok(),
        "resolve succeeds even with empty file list and refused manifest"
    );
    if let Ok(resolved) = resolved {
        assert_eq!(resolved.refused.len(), 1_usize, "retains refused manifest");
    }
    assert_eq!(
        sink.members.len(),
        1_usize,
        "manifest reader emits row even with empty file list"
    );
}

#[test]
fn propagates_project_errors() {
    let request = sample_request();
    let mut symbols = Symbols::default();
    let mut sink = Sink::default();

    let ctx_engine = LinkedProject::new(
        MockProjectUseCase {
            mode: ProjectMode::FailContext,
        },
        Off,
    );
    let ctx_err = ctx_engine.project(&request, &mut symbols, &mut sink);
    assert!(
        matches!(
            &ctx_err,
            Err(ProjectError::Context { reason }) if reason.as_ref() == "missing root"
        ),
        "propagates ProjectError::Context"
    );
    assert_eq!(
        ctx_err.err().map(|err| err.to_string()),
        Some("project context: missing root".to_owned()),
        "Context error formats with build 139 text"
    );

    let man_engine = LinkedProject::new(
        MockProjectUseCase {
            mode: ProjectMode::FailManifest,
        },
        Off,
    );
    let man_err = man_engine.project(&request, &mut symbols, &mut sink);
    assert!(
        matches!(
            &man_err,
            Err(ProjectError::Manifest { reason }) if reason.as_ref() == "corrupt manifest"
        ),
        "propagates ProjectError::Manifest"
    );
    assert_eq!(
        man_err.err().map(|err| err.to_string()),
        Some("a manifest does not parse: corrupt manifest".to_owned()),
        "Manifest error formats with build 139 text"
    );

    let mut rows = ProjectFileRows::new();
    let unsupported = ctx_engine.file_rows(
        &request,
        FileId::from(0_u32),
        &Bytes::default(),
        &ObservedEntries::default(),
        &mut symbols,
        &mut rows,
    );
    assert!(
        matches!(unsupported, Err(ProjectError::Unsupported)),
        "propagates ProjectError::Unsupported"
    );
    assert_eq!(
        unsupported.err().map(|err| err.to_string()),
        Some("the language does not read a file's project relations alone".to_owned()),
        "Unsupported error formats with build 139 text"
    );
}

#[test]
fn file_rows_drains_into_row_writer_preserving_partials() {
    let engine = LinkedProject::new(
        MockProjectUseCase {
            mode: ProjectMode::PerFileRows,
        },
        Off,
    );
    let request = sample_request();
    let mut entries = ProjectEntries::default();
    engine.file_entries(
        &request,
        FileId::from(3_u32),
        &Bytes::default(),
        &mut entries,
    );
    assert_eq!(
        entries.0,
        vec![FilePath::from("member.cfg".to_owned())],
        "collects file entries"
    );

    let mut symbols = Symbols::default();
    let mut buffer = ProjectFileRows::new();
    let result = engine.file_rows(
        &request,
        FileId::from(3_u32),
        &Bytes::default(),
        &ObservedEntries::default(),
        &mut symbols,
        &mut buffer,
    );
    assert!(result.is_ok(), "per-file project rows succeed");

    let mut sink = Sink::default();
    buffer.drain_into(&mut sink);
    assert_eq!(
        sink.members,
        vec![WorkspaceMemberRow {
            workspace: FileId::from(3_u32),
            package: FileId::from(9_u32),
        }],
        "drained rows preserve exact workspace member row"
    );
    assert_eq!(
        sink.partials,
        vec!["3:unlisted sibling:Kind(RowKind(\"member\"))".to_owned()],
        "drained partials preserve file, cause, and missing kind"
    );
}
