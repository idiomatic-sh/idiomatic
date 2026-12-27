//! Unit tests for the linked `LanguagePort` adapter.

use super::constants::{OBSERVATION_RECEIPT_DIFFERS, TWO_LANGUAGES_UNLISTED};
use super::errors::LanguageError;
use super::factory;
use super::interface::LanguagePortServicePort;
use super::types::{
    FileNote, LanguageNumber, ManifestReading, ProjectAnswer, ProjectToRead, RefusedManifest,
};
use crate::author::concepts::symbol_table::types::Symbols;
use crate::author::types::{
    Bytes, DependencyFingerprint, EntryObservation, FilePath, FixedNames, GivenProjectInventory,
    ManifestName, ObservedEntries, ObservedEntryState, PrimaryFileRole, ProjectDependency,
    ProjectDependencyState, ProjectEntries, ProjectSearchScope, Repository, RootPath, SourcePath,
    ToolMessage,
};
use crate::connection as language_connection;
use crate::connection::concepts::languages::types::Languages;
use crate::connection::concepts::manifest::types::{
    PerFileSupport, ProjectRequest, Refused, Resolved,
};
use crate::connection::concepts::project_rows::types::Delivery;
use crate::connection::concepts::project_rows::types::ProjectFileRows;
use crate::connection::concepts::source_words::types::SourceWords;
use crate::connection::concepts::typed_reader::interface::{
    NumberedConsumerServicePort as NumberedConsumer, VisitServicePort,
};
use crate::connection::concepts::vocabulary::types::{
    FieldNames, ParseConfigurationIdentity, SkippedDirectory, WalkKinds, WalkVocabulary, WordForm,
};
use crate::connection::concepts::walk_engine::interface::{
    NumberedReaderServicePort as NumberedReader, WalkEngineServicePort as WalkEngine,
};
use crate::connection::concepts::{languages, project_rows, vocabulary};
use crate::connection::errors::{ProjectError, WalkError};
use crate::connection::interface::ConnectionServicePort as _;
use crate::connection::types::FillDemand;
use crate::connection::types::LanguageBuild;
use crate::connection::types::LanguageConnection;
use crate::connection::types::{
    Coverage, FileRelation, ProjectUse, Recognition, RenderSupport, VisitRequest,
};
use crate::project::concepts::linked::interface::LinkedServicePort as ProjectEngine;
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_relations::catalog::schema::WorkspaceMemberRow;
use ryo_relations::rows::types::TextCarriage;
use ryo_relations::{
    catalog::types::{Expansions, Relation},
    cells::types::FileId,
    description::types::LanguageName,
    row_writer::types::{Missing, ReportText},
    rows::interface::RowsServicePort as Rows,
    terms::types::{AbsenceCause, UnknownName},
};
use ryo_table::table::types::{Count, NameText};
use ryo_tree::tree_read::types::KindBits;
use ryo_tree::tree_read::types::TokenDemand;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, RwLock};

macro_rules! compact_methods {
    ($(fn $name:ident $(<$($gen:ident),+>)? ($($params:tt)*) $(-> $ret:ty)? { $($body:tt)* })*) => {
        $(fn $name $(<$($gen),+>)? ($($params)*) $(-> $ret)? { $($body)* })*
    };
}

struct NoopReader;
impl NumberedReader for NoopReader {
    type Session<'a, C>
        = Self
    where
        C: NumberedConsumer + 'a;
    fn release_tree(&mut self) {}
    fn retained_kinds(&self) -> &[KindBits] {
        &[]
    }
}
impl<C: NumberedConsumer> From<(&mut NoopReader, &mut C)> for NoopReader {
    fn from(_: (&mut Self, &mut C)) -> Self {
        Self
    }
}
impl VisitServicePort for NoopReader {
    fn visit(&mut self, _: VisitRequest<'_>, _: &mut Symbols) -> Result<(), WalkError> {
        Err(WalkError::Unsupported)
    }
}

struct StubWalk(&'static [UnknownName]);
impl WalkEngine for StubWalk {
    type Reader<'a> = NoopReader;
    compact_methods! {
        fn capabilities(&self) -> crate::connection::concepts::walk_engine::types::OptionalCapabilities {
            crate::connection::concepts::walk_engine::types::OptionalCapabilities(Vec::new())
        }
        fn configuration_identity(&self) -> ParseConfigurationIdentity<'_> { ParseConfigurationIdentity::from("") }
        fn coverage(&self, _: Relation) -> Coverage { Coverage::Absent(AbsenceCause::NoSuchConstruct) }
        fn includes_expansions(&self, _: Relation) -> Expansions { Expansions::Excluded }
        fn kind_count(&self) -> Count { Count::from(1_usize) }
        fn named_declarations(&self) -> &'static [FileRelation] { &[] }
        fn open(&self) -> Self::Reader<'_> { NoopReader }
        fn fill_demand(&self, _: Relation) -> FillDemand { FillDemand::Unwanted }
        fn node_id_demand(&self) -> TokenDemand { TokenDemand::NodesOnly }
        fn projections(&self) -> &'static [Relation] { &[] }
        fn recognizes(&self, _: SourcePath<'_>) -> Recognition { Recognition::Declines }
        fn render_support(&self) -> RenderSupport { RenderSupport::Unsupported }
        fn skips(&self) -> &'static [SkippedDirectory] { &[] }
        fn source_words(&self) -> SourceWords { SourceWords::Undeclared }
        fn classify_source_words(&self, texts: &[NameText<'_>], out: &mut [WordForm]) {
            for (_, slot) in texts.iter().zip(out) {
                *slot = WordForm::NotIdentifier;
            }
        }
        fn spells(&self, _: KindBits) -> TextCarriage { TextCarriage::Omitted }
        fn unknown_reasons(&self) -> &'static [UnknownName] { self.0 }
        fn uses_project(&self) -> ProjectUse { ProjectUse::Ignores }
        fn vocabulary(&self) -> WalkVocabulary {
            WalkVocabulary {
                grammar: Vec::new(),
                roots: Vec::new(),
                node_kinds: 0_usize.into(),
                kinds: WalkKinds(vec![NameText::from("root")]),
                fields: FieldNames(vec![NameText::from("")]),
                fixed: FixedNames::empty(),
            }
        }
    }
}

type NoteLog = Arc<RwLock<Vec<Vec<Vec<u8>>>>>;

struct OkReply {
    refused: Vec<Refused>,
    unlisted: Vec<FilePath>,
    consulted: Vec<ProjectDependency>,
    emit_row: bool,
    emit_partial: bool,
}

enum ReplyMode {
    Ok(OkReply),
    AlteredReceipt { emit: bool },
    FailManifest(&'static str),
}

struct MockProject {
    manifests: &'static [ManifestName],
    entries: Vec<FilePath>,
    candidate_buffer: Arc<AtomicUsize>,
    seen_notes: NoteLog,
    mode: ReplyMode,
}

impl ProjectEngine for MockProject {
    compact_methods! {
        fn coverage(&self, relation: Relation) -> Coverage {
            if relation == Relation::WorkspaceMember {
                Coverage::Answers
            } else {
                Coverage::Elsewhere
            }
        }
        fn per_file_support(&self) -> PerFileSupport { PerFileSupport::Unsupported }
        fn per_file_relations(&self) -> &'static [Relation] { &[] }
        fn file_entries(&self, _: &ProjectRequest<'_>, _: FileId, _: &Bytes, _: &mut ProjectEntries) {}
        fn file_rows(&self, _: &ProjectRequest<'_>, _: FileId, _: &Bytes, _: &ObservedEntries, _: project_rows::types::ProjectOutput<'_>) -> Result<Resolved, ProjectError> {
            Err(ProjectError::Unsupported)
        }
        fn manifest_names(&self) -> &'static [ManifestName] { self.manifests }
        fn primary_role(&self, _: SourcePath<'_>) -> PrimaryFileRole { PrimaryFileRole::Source }
        fn project_entries(&self, _: &ProjectRequest<'_>, entries: &mut ProjectEntries) {
            entries.0.extend(self.entries.iter().cloned());
            self.candidate_buffer.store(entries.0.as_ptr().addr(), Ordering::Relaxed);
        }
        fn project(&self, request: &ProjectRequest<'_>, out: project_rows::types::ProjectOutput<'_>) -> Result<Resolved, ProjectError> {
            let out = out.rows;
            if let Ok(mut log) = self.seen_notes.write() {
                log.push(request.notes.iter().map(|note| <&[u8]>::from(*note).to_vec()).collect());
            }
            let emit_sample = |sink: &mut ProjectFileRows, partial: bool| {
                Rows::<WorkspaceMemberRow>::write(sink, WorkspaceMemberRow { workspace: FileId::from(0_u32), package: FileId::from(1_u32) });
                if partial {
                    Rows::<WorkspaceMemberRow>::partial(sink, ReportText::from("partial"), Missing::Any);
                    Rows::<WorkspaceMemberRow>::partial_at(sink, FileId::from(1_u32), ReportText::from("partial-at"), Missing::Any);
                }
            };
            match &self.mode {
                ReplyMode::Ok(reply) => {
                    if reply.emit_row { emit_sample(out, reply.emit_partial); }
                    Ok(Resolved {
                        refused: reply.refused.clone(),
                        unlisted: reply.unlisted.clone(),
                        consulted: reply.consulted.clone(),
                        observed_entries: request.observed_entries.as_ref().to_vec(),
                        ..Resolved::empty()
                    })
                }
                ReplyMode::AlteredReceipt { emit } => {
                    if *emit { emit_sample(out, true); }
                    Ok(Resolved {
                        observed_entries: vec![EntryObservation { path: file_path("tampered.cfg"), state: ObservedEntryState::File }],
                        ..Resolved::empty()
                    })
                }
                ReplyMode::FailManifest(text) => {
                    emit_sample(out, true);
                    Err(ProjectError::Manifest { reason: tool_msg(text) })
                }
            }
        }
    }
}

#[derive(Default)]
struct CountingWriter {
    workspace_rows: usize,
    partials: usize,
}

macro_rules! noop_rows {
    ( $( $group:ident { $( $variant:ident $module:ident $row:ident $column:ident ; )* } )* ) => {
        $( $(
            impl Rows<::ryo_relations::catalog::schema::$row> for CountingWriter {
                fn write(&mut self, _: ::ryo_relations::catalog::schema::$row) {
                    if Relation::$variant == Relation::WorkspaceMember { self.workspace_rows += 1_usize; }
                }
                fn partial(&mut self, _: ReportText<'_>, _: Missing) { self.partials += 1_usize; }
                fn partial_at(&mut self, _: FileId, _: ReportText<'_>, _: Missing) { self.partials += 1_usize; }
            }
        )* )*
    };
}
ryo_relations::each_relation!(noop_rows);

compact_methods! {
    fn file_path(text: &str) -> FilePath { FilePath::from(text.to_owned()) }
    fn tool_msg(text: &str) -> ToolMessage { ToolMessage::from(text.to_owned()) }
    fn ok_mode(refused: Vec<Refused>, unlisted: Vec<FilePath>, emit_row: bool) -> ReplyMode {
        ReplyMode::Ok(OkReply { refused, unlisted, consulted: Vec::new(), emit_row, emit_partial: false })
    }
    fn make_conn(
        meta: (&str, &str),
        reasons: &'static [UnknownName],
        manifests: &'static [ManifestName],
        entries: &[&str],
        seen_notes: NoteLog,
        mode: ReplyMode,
    ) -> LanguageConnection<StubWalk,MockProject> {
        registration(
            LanguageName::from(meta.0.to_owned()),
            LanguageBuild::from(meta.1.to_owned()),
            StubWalk(reasons),
            MockProject { manifests, candidate_buffer: Arc::default(), entries: entries.iter().map(|entry| file_path(entry)).collect(), seen_notes, mode },
        )
    }
    fn conn(name: &str, mode: ReplyMode) -> LanguageConnection<StubWalk,MockProject> {
        make_conn((name, "0.1.0"), &[], &[], &[], NoteLog::default(), mode)
    }
    fn with_req<R>(files: &[FilePath], notes: &[FileNote], body: impl FnOnce(&ProjectToRead<'_>) -> R) -> R {
        let (root, scope, inventory, observed) = (RootPath::from("/repo".to_owned()), ProjectSearchScope::Undeclared, GivenProjectInventory::empty(), ObservedEntries::empty());
        let req = ProjectToRead { root: &root, repository: Repository::Given, search_scope: &scope, given_inventory: &inventory, observed_entries: &observed, manifests: &[], files, notes, wanted: &[Relation::WorkspaceMember] };
        body(&req)
    }
    fn run_project_with_counts(connections: Vec<LanguageConnection<StubWalk,MockProject>>, files: &[FilePath], notes: &[FileNote]) -> (Result<ProjectAnswer, LanguageError>, usize, usize) {
        let port = port(Languages(connections), Recorder::default());
        with_req(files, notes, |req| {
            let (mut symbols, mut writer) = (Symbols::empty(), CountingWriter::default());
            let mut rows = ProjectFileRows::empty();
            let result = port.project(req, project_rows::types::ProjectOutput { symbols: &mut symbols, rows: &mut rows });
            let _delivered=Delivery::from((&mut rows,&mut writer));
            (result, writer.workspace_rows, writer.partials)
        })
    }
    fn run_project(connections: Vec<LanguageConnection<StubWalk,MockProject>>, files: &[FilePath], notes: &[FileNote]) -> Result<ProjectAnswer, LanguageError> {
        run_project_with_counts(connections, files, notes).0
    }
    fn assert_manifest_err(connections: Vec<LanguageConnection<StubWalk,MockProject>>, expected: &str, label: &str) {
        let err = Err(LanguageError::Manifest { reason: tool_msg(expected) });
        assert_eq!(run_project(connections, &[], &[]), err, "{label}");
    }
    fn ok_full(unlisted: &[&str], consulted: Vec<ProjectDependency>, emit_row: bool, emit_partial: bool) -> ReplyMode {
        ReplyMode::Ok(OkReply { refused: Vec::new(), unlisted: unlisted.iter().map(|path| file_path(path)).collect(), consulted, emit_row, emit_partial })
    }
    fn dep(path: &str, state: ProjectDependencyState) -> ProjectDependency { ProjectDependency { path: file_path(path), state } }
    fn verify_linked_adapter() {
        macro_rules! unk {
            ($code:literal, $text:literal) => { UnknownName { reason: ryo_relations::terms::types::UnknownReason::declared::<$code>(), text: ryo_relations::terms::types::ReasonName::literal($text) } };
        }
        static REASONS_A: &[UnknownName] = &[unk!(1_u8, "dynamic-ref")];
        static REASONS_B: &[UnknownName] = &[unk!(1_u8, "dynamic-ref"), unk!(2_u8, "macro-ref")];
        static MANIFESTS_A: &[ManifestName] = &[ManifestName::literal(b"pkg.cfg")];
        let refused = vec![Refused { path: file_path("bad/pkg.cfg"), reason: tool_msg("syntax issue") }];
        let first = make_conn(("alpha", "1.0.0"), REASONS_A, MANIFESTS_A, &["b.cfg", "a.cfg"], NoteLog::default(), ok_mode(refused, Vec::new(), true));
        let second = make_conn(("beta", "2.0.0"), REASONS_B, &[], &["a.cfg"], NoteLog::default(), ok_mode(Vec::new(), Vec::new(), true));
        let kit = Recorder::default();
        let port = port(Languages(vec![first, second]), kit.clone());
        assert_eq!(port.connections().len(), 2_usize, "preserves link count");
        let linked_vals = port.linked();
        let names: Vec<_> = linked_vals.0.iter().map(AsRef::as_ref).collect();
        assert_eq!(names, vec!["alpha 1.0.0", "beta 2.0.0"], "names");
        assert_eq!(port.unknown_reasons().0.len(), 2_usize, "dedups reasons");
        assert_eq!(port.reads_manifest(&file_path("nested/pkg.cfg")), ManifestReading::Read, "slash");
        assert_eq!(port.reads_manifest(&file_path("nested\\pkg.cfg")), ManifestReading::Read, "backslash");
        assert_eq!(port.reads_manifest(&file_path("nested/other.cfg")), ManifestReading::NotRead, "declines");
        with_req(&[], &[], |req| {
            assert_eq!(port.project_entries(req).0, vec![file_path("a.cfg"), file_path("b.cfg")], "entries");
            let (mut symbols, mut writer) = (Symbols::empty(), CountingWriter::default());
            let mut rows = ProjectFileRows::empty();
            let answer = port
                .project(req, project_rows::types::ProjectOutput { symbols: &mut symbols, rows: &mut rows })
                .expect("mixed refusal succeeds");
            let _delivered=Delivery::from((&mut rows,&mut writer));
            let want = vec![RefusedManifest { language: LanguageName::from("alpha".to_owned()), path: file_path("bad/pkg.cfg"), reason: tool_msg("syntax issue") }];
            assert_eq!(answer.refused, want, "refused manifest tagged");
            assert_eq!(writer.workspace_rows, 2_usize, "rows from both retained");
        });
        let snapshot = kit.snapshot().expect("all calls completed");
        let points = &snapshot.threads[&std::thread::current().id()].points;
        let candidates = &points["language.project.candidates"];
        assert_eq!(candidates.calls, 1);
        assert_eq!(candidates.counts["entries"], 3);
        let entries = &points["language.project_entries"];
        assert_eq!(entries.calls, 1);
        assert_eq!(entries.counts["entries"], 2);
    }
    fn verify_per_language_notes() {
        let (seen_a, seen_b) = (NoteLog::default(), NoteLog::default());
        let empty = || ok_mode(Vec::new(), Vec::new(), false);
        let first = make_conn(("alpha", "0.1.0"), &[], &[], &[], Arc::clone(&seen_a), empty());
        let second = make_conn(("beta", "0.1.0"), &[], &[], &[], Arc::clone(&seen_b), empty());
        let files = [file_path("one.src"), file_path("two.src"), file_path("three.src")];
        let note = |lang, data: &[u8]| FileNote::Written { language: LanguageNumber::from(lang), notes: Bytes::from(data.to_vec()) };
        let notes = [note(0_u32, b"alpha-note"), note(1_u32, b"beta-note"), FileNote::Unwritten];
        let answer = run_project(vec![first, second], &files, &notes).expect("ok");
        assert!(answer.refused.is_empty(), "no manifests refused");
        let want_a = vec![vec![b"alpha-note".to_vec(), Vec::new(), Vec::new()]];
        let want_b = vec![vec![Vec::new(), b"beta-note".to_vec(), Vec::new()]];
        assert_eq!(seen_a.read().ok().as_deref(), Some(&want_a), "first notes");
        assert_eq!(seen_b.read().ok().as_deref(), Some(&want_b), "second notes");
    }
    fn verify_no_leak_on_second_language_failure() {
        let cases = [
            (conn("alpha", ok_full(&[], Vec::new(), true, true)), conn("beta", ReplyMode::AlteredReceipt { emit: true }), "receipt"),
            (conn("alpha", ok_full(&["a.cfg"], Vec::new(), true, true)), conn("beta", ok_full(&["b.cfg"], Vec::new(), true, false)), "unlisted"),
            (conn("alpha", ok_full(&[], Vec::new(), true, true)), conn("beta", ReplyMode::FailManifest("boom")), "manifest"),
        ];
        for (first, second, label) in cases {
            let (result, rows, partials) = run_project_with_counts(vec![first, second], &[], &[]);
            let err = result.expect_err(&format!("{label}: project must fail"));
            assert!(!err.to_string().is_empty(), "{label}: error must carry a message");
            assert_eq!((rows, partials), (0_usize, 0_usize), "{label}: zero rows and partials leak");
        }
    }
    fn verify_unlisted_order_and_consulted_dedup() {
        let present = ProjectDependencyState::Present(DependencyFingerprint::from(42_u128));
        let missing = ProjectDependencyState::Missing;
        let first = conn("alpha", ok_full(&["b.cfg", "a.cfg"], vec![dep("cfg.toml", present), dep("cfg.toml", missing)], true, false));
        let second = conn("beta", ok_full(&["a.cfg", "b.cfg", "a.cfg"], vec![dep("cfg.toml", present)], false, false));
        let (result, rows, partials) = run_project_with_counts(vec![first, second], &[], &[]);
        let Ok(answer) = result else { panic!("matching unlisted manifests must succeed"); };
        assert_eq!(answer.unlisted, vec![file_path("a.cfg"), file_path("b.cfg")], "unlisted sorted");
        assert_eq!(answer.consulted, vec![dep("cfg.toml", missing), dep("cfg.toml", present)], "deduped consulted");
        assert_eq!((rows, partials), (1_usize, 0_usize), "rows drained once all pass");
    }
}

#[test]
fn candidate_inventory_removes_nonadjacent_repeats_without_collapsing_distinct_paths() {
    let candidate_buffer = Arc::new(AtomicUsize::new(0));
    let language = registration(
        LanguageName::from("alpha".to_owned()),
        LanguageBuild::from("1".to_owned()),
        StubWalk(&[]),
        MockProject {
            manifests: &[],
            entries: ["b/x", "a/x", "b/x", "a/X"].map(file_path).to_vec(),
            candidate_buffer: Arc::clone(&candidate_buffer),
            seen_notes: NoteLog::default(),
            mode: ok_mode(Vec::new(), Vec::new(), false),
        },
    );
    let port = port(Languages(vec![language]), Recorder::default());
    let candidates = with_req(&[], &[], |request| port.project_entries(request));
    assert_eq!(
        candidates.0,
        [file_path("a/X"), file_path("a/x"), file_path("b/x")]
    );
    assert_eq!(
        candidate_buffer.load(Ordering::Relaxed),
        candidates.0.as_ptr().addr()
    );
}

#[test]
fn linked_adapter_reports_connections_and_refusals() {
    verify_linked_adapter();
}

#[test]
fn each_language_reads_only_its_own_notes() {
    verify_per_language_notes();
}

#[test]
fn the_port_refuses_two_languages_that_name_different_unlisted_manifests() {
    let first = conn("alpha", ok_full(&["a.cfg"], Vec::new(), false, false));
    let second = conn("beta", ok_full(&["b.cfg"], Vec::new(), false, false));
    assert_manifest_err(vec![first, second], TWO_LANGUAGES_UNLISTED, "unlisted");
}

#[test]
fn the_port_refuses_a_changed_observation_receipt() {
    let first = conn("alpha", ReplyMode::AlteredReceipt { emit: false });
    assert_manifest_err(vec![first], OBSERVATION_RECEIPT_DIFFERS, "receipt");
}

#[test]
fn a_failed_project_operation_stops_the_project() {
    let first = conn("alpha", ReplyMode::FailManifest("broken manifest"));
    assert_manifest_err(
        vec![first],
        "a manifest does not parse: broken manifest",
        "project error",
    );
}

#[test]
fn failed_second_language_leaks_zero_rows_and_partials_to_caller() {
    verify_no_leak_on_second_language_failure();
}

#[test]
fn unlisted_manifests_agree_regardless_of_order_and_consulted_dedups_non_adjacent() {
    verify_unlisted_order_and_consulted_dedup();
}

#[test]
fn unrelated_wanted_relations_short_circuit_language_project_and_entries() {
    let failing = conn("alpha", ReplyMode::FailManifest("must not run"));
    let port = port(Languages(vec![failing]), Recorder::default());
    let root = RootPath::from("/repo".to_owned());
    let scope = ProjectSearchScope::Undeclared;
    let inventory = GivenProjectInventory::empty();
    let observed = ObservedEntries::empty();
    let wanted = [Relation::SyntaxTree];
    let req = ProjectToRead {
        root: &root,
        repository: Repository::Given,
        search_scope: &scope,
        given_inventory: &inventory,
        observed_entries: &observed,
        manifests: &[],
        files: &[],
        notes: &[],
        wanted: &wanted,
    };
    let entries = port.project_entries(&req);
    assert!(
        entries.0.is_empty(),
        "unrelated wanted relations must skip project_entries"
    );
    let (mut symbols, mut writer) = (Symbols::empty(), CountingWriter::default());
    let mut rows = ProjectFileRows::empty();
    let answer = port
        .project(
            &req,
            project_rows::types::ProjectOutput {
                symbols: &mut symbols,
                rows: &mut rows,
            },
        )
        .expect("unrelated wanted relations must short-circuit before failing adapter");
    let _delivered = Delivery::from((&mut rows, &mut writer));
    assert_eq!(answer.refused.len(), 0_usize);
    assert_eq!(writer.workspace_rows, 0_usize);
}

#[test]
fn empty_demand_skips_the_same_project_that_answers_requested_entries_and_rows() {
    let connection = make_conn(
        ("alpha", "1.0.0"),
        &[],
        &[],
        &["pkg.cfg"],
        NoteLog::default(),
        ok_mode(Vec::new(), Vec::new(), true),
    );
    let port = port(Languages(vec![connection]), Recorder::default());
    with_req(&[], &[], |requested| {
        let empty = ProjectToRead {
            wanted: &[],
            ..*requested
        };
        let mut symbols = Symbols::empty();
        let mut sink = CountingWriter::default();
        let mut rows = ProjectFileRows::empty();
        assert_eq!(port.project_entries(&empty).0.len(), 0);
        let _skipped = port
            .project(
                &empty,
                project_rows::types::ProjectOutput {
                    symbols: &mut symbols,
                    rows: &mut rows,
                },
            )
            .expect("no demand");
        let _delivered = Delivery::from((&mut rows, &mut sink));
        assert_eq!(sink.workspace_rows, 0);
        assert_eq!(
            port.project_entries(requested).0,
            vec![file_path("pkg.cfg")]
        );
        let _answered = port
            .project(
                requested,
                project_rows::types::ProjectOutput {
                    symbols: &mut symbols,
                    rows: &mut rows,
                },
            )
            .expect("requested");
        let _next_delivery = Delivery::from((&mut rows, &mut sink));
        assert_eq!(sink.workspace_rows, 1);
    });
}

#[test]
fn validated_batches_append_in_order_and_a_failed_read_preserves_prior_rows() {
    let success = conn("alpha", ok_mode(Vec::new(), Vec::new(), true));
    let failure = conn("beta", ReplyMode::AlteredReceipt { emit: true });
    let accepted = port(Languages(vec![success]), Recorder::default());
    let rejected = port(Languages(vec![failure]), Recorder::default());
    let failing = port(
        Languages(vec![conn(
            "gamma",
            ReplyMode::FailManifest("after writing"),
        )]),
        Recorder::default(),
    );
    let mut rows = ProjectFileRows::empty();
    let mut symbols = Symbols::empty();
    let prior = WorkspaceMemberRow {
        workspace: FileId::from(3),
        package: FileId::from(4),
    };
    rows.write(prior);
    let mut expected = ProjectFileRows::empty();
    expected.write(prior);
    expected.write(WorkspaceMemberRow {
        workspace: FileId::from(0),
        package: FileId::from(1),
    });

    with_req(&[], &[], |request| {
        let _answer = accepted
            .project(
                request,
                project_rows::types::ProjectOutput {
                    symbols: &mut symbols,
                    rows: &mut rows,
                },
            )
            .expect("valid batch");
        assert_eq!(rows, expected);
        let _error = rejected
            .project(
                request,
                project_rows::types::ProjectOutput {
                    symbols: &mut symbols,
                    rows: &mut rows,
                },
            )
            .expect_err("changed receipt");
        assert_eq!(rows, expected);
        let error = failing
            .project(
                request,
                project_rows::types::ProjectOutput {
                    symbols: &mut symbols,
                    rows: &mut rows,
                },
            )
            .expect_err("failed after writing a row and partial reports");
        assert!(matches!(error, LanguageError::Manifest { .. }));
        assert_eq!(rows, expected);
    });
}

fn registration<W, P>(
    name: LanguageName,
    build: LanguageBuild,
    walk: W,
    project: P,
) -> LanguageConnection<W, P>
where
    W: WalkEngine,
    P: ProjectEngine,
{
    language_connection::factory::new(walk, project, Off).connect(name, build)
}

fn port(
    languages: Languages<StubWalk, MockProject>,
    kit: Recorder,
) -> impl LanguagePortServicePort<Walk = StubWalk, Project = MockProject, Instruments = Recorder> {
    factory::new(
        languages::factory::new(
            languages,
            vocabulary::factory::new(kit.clone()),
            kit.clone(),
        ),
        project_rows::factory::new(kit.clone()),
        kit,
    )
}

#[test]
fn empty_registry_has_no_languages() {
    check(&port(Languages::empty(), Recorder::default()));
}

fn check(service: &impl LanguagePortServicePort) {
    assert!(service.connections().is_empty());
    assert_eq!(service.linked().0.len(), 0);
}
