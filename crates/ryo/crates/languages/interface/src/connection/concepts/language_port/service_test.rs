//! Unit tests for the linked `LanguagePort` adapter.

use super::constants::{OBSERVATION_RECEIPT_DIFFERS, TWO_LANGUAGES_UNLISTED};
use super::errors::LanguageError;
use super::interface::LanguagePort as _;
use super::service::linked;
use super::types::{
    FileNote, LanguageNumber, ManifestReading, ProjectAnswer, ProjectToRead, RefusedManifest,
};
use crate::author::concepts::symbol_table::types::Symbols;
use crate::author::types::{
    Bytes, EntryObservation, FilePath, FixedNames, GivenProjectInventory, ManifestName,
    ObservedEntries, ObservedEntryState, PrimaryFileRole, ProjectEntries, ProjectSearchScope,
    Repository, RootPath, SourcePath, ToolMessage,
};
use crate::connection::concepts::file_project::interface::FileProject;
use crate::connection::concepts::language_connection::interface::{NumberedReader, WalkEngine};
use crate::connection::concepts::language_connection::types::LanguageConnection;
use crate::connection::concepts::languages::types::Languages;
use crate::connection::concepts::manifest::interface::ProjectEngine;
use crate::connection::concepts::manifest::types::{ProjectRequest, Refused, Resolved};
use crate::connection::concepts::project_rows::types::ProjectFileRows;
use crate::connection::concepts::source_words::types::SourceWords;
use crate::connection::concepts::typed_reader::types::NumberedFile;
use crate::connection::concepts::vocabulary::types::{
    FieldNames, LanguageBuild, ParseConfigurationIdentity, SkippedDirectory, WalkKinds,
    WalkVocabulary,
};
use crate::connection::errors::{ProjectError, WalkError};
use crate::connection::types::{
    Coverage, FileRelation, LanguageNaming, ProjectUse, Recognition, RelationNeeds, WalkRequest,
};
use instrumentation::Off;
use ryo_operators::TextCarriage;
use ryo_relations::workspace_member::WorkspaceMemberRow;
use ryo_relations::{
    AbsenceCause, Expansions, FileId, LanguageName, Missing, OptionalCapability, Relation,
    ReportText, RowWriter, Rows, UnknownName,
};
use ryo_table::{Count, NameText};
use ryo_tree::{FileTree, KindBits};
use std::sync::{Arc, Mutex};

macro_rules! compact_methods {
    ($(fn $name:ident($($params:tt)*) $(-> $ret:ty)? { $($body:tt)* })*) => {
        $(fn $name($($params)*) $(-> $ret)? { $($body)* })*
    };
}

struct NoopReader;
impl NumberedReader for NoopReader {
    compact_methods! {
        fn visit(&mut self, _: WalkRequest<'_>, _: RelationNeeds<'_>, _: &[&FileRelation], _: &dyn FileProject, _: &mut FileTree, _: &mut Symbols, _: &mut dyn FnMut(NumberedFile<'_>, &mut Symbols)) -> Result<(), WalkError> {
            Err(WalkError::Unsupported)
        }
    }
}

struct StubWalk(&'static [UnknownName]);
impl WalkEngine for StubWalk {
    compact_methods! {
        fn capabilities(&self) -> Vec<OptionalCapability> { Vec::new() }
        fn configuration_identity(&self) -> ParseConfigurationIdentity<'_> { ParseConfigurationIdentity::from("") }
        fn coverage(&self, _: Relation) -> Coverage { Coverage::Absent(AbsenceCause::NoSuchConstruct) }
        fn includes_expansions(&self, _: Relation) -> Expansions { Expansions::Excluded }
        fn kind_count(&self) -> Count { Count::from(1_usize) }
        fn named_declarations(&self) -> &'static [FileRelation] { &[] }
        fn open(&self) -> Box<dyn NumberedReader + '_> { Box::new(NoopReader) }
        fn projections(&self) -> &'static [Relation] { &[] }
        fn recognizes(&self, _: SourcePath<'_>, _: LanguageNaming) -> Recognition { Recognition::Declines }
        fn skips(&self) -> &'static [SkippedDirectory] { &[] }
        fn source_words(&self) -> SourceWords { SourceWords::Undeclared }
        fn spells(&self, _: KindBits) -> TextCarriage { TextCarriage::Omitted }
        fn unknown_reasons(&self) -> &'static [UnknownName] { self.0 }
        fn uses_project(&self) -> ProjectUse { ProjectUse::Ignores }
        fn vocabulary(&self) -> WalkVocabulary {
            WalkVocabulary {
                kinds: WalkKinds(vec![NameText::from("root")]),
                fields: FieldNames(vec![NameText::from("")]),
                fixed: FixedNames::default(),
            }
        }
    }
}

type NoteLog = Arc<Mutex<Vec<Vec<Vec<u8>>>>>;

enum ReplyMode {
    Ok(Vec<Refused>, Vec<FilePath>, bool),
    AlteredReceipt,
    FailManifest(&'static str),
}

struct MockProject {
    manifests: &'static [ManifestName],
    entries: Vec<FilePath>,
    seen_notes: NoteLog,
    mode: ReplyMode,
}

impl ProjectEngine for MockProject {
    compact_methods! {
        fn coverage(&self, _: Relation) -> Coverage { Coverage::Answers }
        fn file_entries(&self, _: &ProjectRequest, _: FileId, _: &Bytes, _: &mut ProjectEntries) {}
        fn file_rows(&self, _: &ProjectRequest, _: FileId, _: &Bytes, _: &ObservedEntries, _: &mut Symbols, _: &mut ProjectFileRows) -> Result<Resolved, ProjectError> {
            Err(ProjectError::Unsupported)
        }
        fn manifest_names(&self) -> &'static [ManifestName] { self.manifests }
        fn primary_role(&self, _: SourcePath<'_>) -> PrimaryFileRole { PrimaryFileRole::Source }
        fn project_entries(&self, _: &ProjectRequest, entries: &mut ProjectEntries) {
            entries.0.extend(self.entries.iter().cloned());
        }
        fn project(&self, request: &ProjectRequest, _: &mut Symbols, out: &mut dyn RowWriter) -> Result<Resolved, ProjectError> {
            if let Ok(mut log) = self.seen_notes.lock() {
                log.push(request.notes.iter().map(|note| <&[u8]>::from(note.as_slice()).to_vec()).collect());
            }
            match &self.mode {
                ReplyMode::Ok(refused, unlisted, emit_row) => {
                    if *emit_row {
                        Rows::<WorkspaceMemberRow>::write(out, WorkspaceMemberRow { workspace: FileId::from(0_u32), package: FileId::from(1_u32) });
                    }
                    Ok(Resolved {
                        refused: refused.clone(),
                        unlisted: unlisted.clone(),
                        observed_entries: request.observed_entries.as_slice().to_vec(),
                        ..Resolved::default()
                    })
                }
                ReplyMode::AlteredReceipt => Ok(Resolved {
                    observed_entries: vec![EntryObservation { path: file_path("tampered.cfg"), state: ObservedEntryState::File }],
                    ..Resolved::default()
                }),
                ReplyMode::FailManifest(text) => Err(ProjectError::Manifest { reason: tool_msg(text) }),
            }
        }
    }
}

#[derive(Default)]
struct CountingWriter {
    workspace_rows: usize,
}

macro_rules! noop_rows {
    ( $( $group:ident { $( $variant:ident $module:ident $row:ident $column:ident ; )* } )* ) => {
        $( $(
            impl Rows<::ryo_relations::$module::$row> for CountingWriter {
                fn write(&mut self, _: ::ryo_relations::$module::$row) {
                    if Relation::$variant == Relation::WorkspaceMember { self.workspace_rows += 1_usize; }
                }
                fn partial(&mut self, _: ReportText<'_>, _: Missing) {}
                fn partial_at(&mut self, _: FileId, _: ReportText<'_>, _: Missing) {}
            }
        )* )*
    };
}
ryo_relations::each_relation!(noop_rows);

fn file_path(text: &str) -> FilePath {
    FilePath::from(text.to_owned())
}

fn tool_msg(text: &str) -> ToolMessage {
    ToolMessage::from(text.to_owned())
}

fn make_conn(
    meta: (&str, &str),
    reasons: &'static [UnknownName],
    manifests: &'static [ManifestName],
    entries: &[&str],
    seen_notes: NoteLog,
    mode: ReplyMode,
) -> LanguageConnection {
    LanguageConnection::new(
        LanguageName::from(meta.0.to_owned()),
        LanguageBuild::from(meta.1.to_owned()),
        StubWalk(reasons),
        MockProject {
            manifests,
            entries: entries.iter().map(|entry| file_path(entry)).collect(),
            seen_notes,
            mode,
        },
    )
}

fn conn(name: &str, mode: ReplyMode) -> LanguageConnection {
    make_conn((name, "0.1.0"), &[], &[], &[], NoteLog::default(), mode)
}

fn with_req<R>(
    files: &[FilePath],
    notes: &[FileNote],
    body: impl FnOnce(&ProjectToRead<'_>) -> R,
) -> R {
    let root = RootPath::from("/repo".to_owned());
    let scope = ProjectSearchScope::Undeclared;
    let inventory = GivenProjectInventory::default();
    let observed = ObservedEntries::default();
    let req = ProjectToRead {
        root: &root,
        repository: Repository::Given,
        search_scope: &scope,
        given_inventory: &inventory,
        observed_entries: &observed,
        manifests: &[],
        files,
        notes,
        wanted: &[Relation::WorkspaceMember],
    };
    body(&req)
}

fn run_project(
    connections: Vec<LanguageConnection>,
    files: &[FilePath],
    notes: &[FileNote],
) -> Result<ProjectAnswer, LanguageError> {
    let port = linked(Languages(connections), Off);
    with_req(files, notes, |req| {
        let (mut symbols, mut writer) = (Symbols::default(), CountingWriter::default());
        port.project(req, &mut symbols, &mut writer)
    })
}

fn assert_manifest_err(connections: Vec<LanguageConnection>, expected: &str, label: &str) {
    let err = Err(LanguageError::Manifest {
        reason: tool_msg(expected),
    });
    assert_eq!(run_project(connections, &[], &[]), err, "{label}");
}

#[test]
fn linked_adapter_reports_connections_and_refusals() {
    macro_rules! unk {
        ($code:expr, $text:expr) => {
            UnknownName {
                reason: ryo_relations::terms::service::unknown_reason_from_le_bytes([$code]),
                text: ryo_relations::terms::service::reason_name_literal($text),
            }
        };
    }
    static REASONS_A: &[UnknownName] = &[unk!(1_u8, b"dynamic-ref")];
    static REASONS_B: &[UnknownName] = &[unk!(1_u8, b"dynamic-ref"), unk!(2_u8, b"macro-ref")];
    static MANIFESTS_A: &[ManifestName] = &[ManifestName::literal(b"pkg.cfg")];

    let refused = vec![Refused {
        path: file_path("bad/pkg.cfg"),
        reason: tool_msg("syntax issue"),
    }];
    let mode_a = ReplyMode::Ok(refused, Vec::new(), true);
    let mode_b = ReplyMode::Ok(Vec::new(), Vec::new(), true);
    let first = make_conn(
        ("alpha", "1.0.0"),
        REASONS_A,
        MANIFESTS_A,
        &["b.cfg", "a.cfg"],
        NoteLog::default(),
        mode_a,
    );
    let second = make_conn(
        ("beta", "2.0.0"),
        REASONS_B,
        &[],
        &["a.cfg"],
        NoteLog::default(),
        mode_b,
    );
    let port = linked(Languages(vec![first, second]), Off);

    assert_eq!(port.connections().len(), 2_usize, "preserves link count");
    let linked_vals = port.linked();
    let names: Vec<_> = linked_vals.0.iter().map(AsRef::as_ref).collect();
    assert_eq!(
        names,
        vec!["alpha 1.0.0", "beta 2.0.0"],
        "names in link order"
    );
    assert_eq!(
        port.unknown_reasons().0.len(),
        2_usize,
        "deduplicates reasons"
    );
    let pkg_cfg = file_path("nested/pkg.cfg");
    assert_eq!(
        port.reads_manifest(&pkg_cfg),
        ManifestReading::Read,
        "matches"
    );
    let other_cfg = file_path("nested/other.cfg");
    assert_eq!(
        port.reads_manifest(&other_cfg),
        ManifestReading::NotRead,
        "declines"
    );

    with_req(&[], &[], |req| {
        let want = vec![file_path("a.cfg"), file_path("b.cfg")];
        assert_eq!(port.project_entries(req).0, want, "sorts and dedups");
        let (mut symbols, mut writer) = (Symbols::default(), CountingWriter::default());
        let answer = port.project(req, &mut symbols, &mut writer);
        assert!(answer.is_ok(), "mixed refusal with Ok(Resolved) succeeds");
        if let Ok(answer) = answer {
            let expected = vec![RefusedManifest {
                language: LanguageName::from("alpha".to_owned()),
                path: file_path("bad/pkg.cfg"),
                reason: tool_msg("syntax issue"),
            }];
            assert_eq!(answer.refused, expected, "refused manifest tagged");
        }
        assert_eq!(writer.workspace_rows, 2_usize, "rows from both retained");
    });
}

#[test]
fn each_language_reads_only_its_own_notes() {
    let (seen_a, seen_b) = (NoteLog::default(), NoteLog::default());
    let empty_ok = || ReplyMode::Ok(Vec::new(), Vec::new(), false);
    let first = make_conn(
        ("alpha", "0.1.0"),
        &[],
        &[],
        &[],
        Arc::clone(&seen_a),
        empty_ok(),
    );
    let second = make_conn(
        ("beta", "0.1.0"),
        &[],
        &[],
        &[],
        Arc::clone(&seen_b),
        empty_ok(),
    );
    let files = [
        file_path("one.src"),
        file_path("two.src"),
        file_path("three.src"),
    ];
    let written = |lang: u32, data: &[u8]| FileNote::Written {
        language: LanguageNumber::from(lang),
        notes: Bytes::from(data.to_vec()),
    };
    let notes = [
        written(0_u32, b"alpha-note"),
        written(1_u32, b"beta-note"),
        FileNote::Unwritten,
    ];
    assert!(
        run_project(vec![first, second], &files, &notes).is_ok(),
        "ok"
    );
    let want_a = vec![vec![b"alpha-note".to_vec(), Vec::new(), Vec::new()]];
    let want_b = vec![vec![Vec::new(), b"beta-note".to_vec(), Vec::new()]];
    assert_eq!(seen_a.lock().ok().as_deref(), Some(&want_a), "first notes");
    assert_eq!(seen_b.lock().ok().as_deref(), Some(&want_b), "second notes");
}

#[test]
fn the_port_refuses_two_languages_that_name_different_unlisted_manifests() {
    let first = conn(
        "alpha",
        ReplyMode::Ok(Vec::new(), vec![file_path("a.cfg")], false),
    );
    let second = conn(
        "beta",
        ReplyMode::Ok(Vec::new(), vec![file_path("b.cfg")], false),
    );
    assert_manifest_err(vec![first, second], TWO_LANGUAGES_UNLISTED, "unlisted");
}

#[test]
fn the_port_refuses_a_changed_observation_receipt() {
    let first = conn("alpha", ReplyMode::AlteredReceipt);
    assert_manifest_err(vec![first], OBSERVATION_RECEIPT_DIFFERS, "receipt");
}

#[test]
fn a_failed_project_operation_stops_the_project() {
    let first = conn("alpha", ReplyMode::FailManifest("broken manifest"));
    assert_eq!(
        run_project(vec![first], &[], &[]),
        Err(LanguageError::Manifest {
            reason: tool_msg("a manifest does not parse: broken manifest"),
        }),
        "project error"
    );
}
