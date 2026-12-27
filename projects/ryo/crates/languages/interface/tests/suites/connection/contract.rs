//! Instrumentation point coverage, multi-language linking, shared skips, and fixed-word stability (`tests.tsv:94`).
use crate::connection_factory;
use crate::project_fixture::{FIXTURE_MANIFEST, FixtureProject, ProjectMode, ProjectRowSink};
use crate::recorder::PointLog;
use crate::second_fixture::SecondWalk;
use crate::subject::author::concepts::symbol_table::types::Symbols;
use crate::subject::author::concepts::token_words;
use crate::subject::author::types::{
    ByteSlice, Bytes, FilePath, FixedWord, GivenProjectInventory, ObservedEntries, ProjectEntries,
    ProjectSearchScope, Repository, RootPath, SourcePath,
};
use crate::subject::connection::concepts::facts::interface::FileFactsServicePort as FactSource;
use crate::subject::connection::concepts::facts::interface::{
    CatalogFillServicePort as _, NamedFillServicePort as _,
};
use crate::subject::connection::concepts::fillers::interface::FillersServicePort as Fillers;
use crate::subject::connection::concepts::fixed::interface::FixedServicePort as _;
use crate::subject::connection::concepts::language_port::interface::LanguagePortServicePort as _;
use crate::subject::connection::concepts::language_port::types::{
    FileNote, LanguageNumber, ManifestReading, ProjectToRead,
};
use crate::subject::connection::concepts::languages::interface::LanguagesServicePort as _;
use crate::subject::connection::concepts::languages::types::Languages;
use crate::subject::connection::concepts::manifest::types::{
    ManifestFile, ManifestText, ProjectRequest,
};
use crate::subject::connection::concepts::project_rows::types::Delivery;
use crate::subject::connection::concepts::project_rows::types::ProjectFileRows;
use crate::subject::connection::concepts::typed_reader::interface::{
    ConsumeServicePort, VisitServicePort as _,
};
use crate::subject::connection::concepts::typed_reader::interface::{
    NumberedConsumerServicePort as NumberedConsumer, TypedReaderServicePort as TypedReader,
};
use crate::subject::connection::concepts::typed_reader::types::NumberedFile;
use crate::subject::connection::concepts::walk_engine::interface::{
    NumberedReaderServicePort as NumberedReader, WalkEngineServicePort as WalkEngine,
};
use crate::subject::connection::concepts::{
    fixed, language_port, languages, project_rows, vocabulary,
};
use crate::subject::connection::types::LanguageConnection;
use crate::subject::connection::types::{
    FactAnswer, FieldRequest, FileRows, FillDemand, FillExtent, LanguageNaming, NamedRequest,
    NoteRequest, Recognition, VisitRequest, WalkRequest, WordRequest,
};
use crate::subject::project::concepts::linked::interface::LinkedServicePort as ProjectEngine;
use crate::subject::walk::concepts::numbered::interface::NumberedServicePort as _;
use crate::walk_fixture::{FIXTURE_SKIP, FixtureWalk, NoProject, SECOND_SKIP, SHARED_SKIP};
use crate::{store_table, walk_fixture};
use instrumentation::PointName;
use instrumentation::{Off, outcome_literal};
use ryo_language::walk::concepts::walk_factory::interface::WalkFactoryServicePort as _;
use ryo_relations::catalog::types::Relation;
use ryo_relations::cells::types::FileId;
use ryo_relations::description::types::LanguageName;
use ryo_relations::terms::types::{AbsenceCause, ReasonName, UnknownName, UnknownReason};
use ryo_symbols::intern::interface::InternServicePort as Dictionaries;
use ryo_symbols::lookup::types::{TextBytes, TextId};
use ryo_table::fill_writer::interface::FillWriterServicePort as _;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Every `language.*` point emitted during vocabulary load, open, walk, numbered visit, fill, named, notes, `token_words`, consume, and project paths.
const REQUIRED_POINTS: [PointName; 19] = [
    instrumentation::point_literal(b"language.vocabulary"),
    instrumentation::point_literal(b"language.vocabulary.freeze"),
    instrumentation::point_literal(b"language.open"),
    instrumentation::point_literal(b"language.open.layer"),
    instrumentation::point_literal(b"language.walk"),
    instrumentation::point_literal(b"language.walk.clear"),
    instrumentation::point_literal(b"language.walk.writer"),
    instrumentation::point_literal(b"language.token_words"),
    instrumentation::point_literal(b"language.notes"),
    instrumentation::point_literal(b"language.numbered_visit"),
    instrumentation::point_literal(b"language.consume"),
    instrumentation::point_literal(b"language.fill.function"),
    instrumentation::point_literal(b"language.fill.comment"),
    instrumentation::point_literal(b"language.named"),
    instrumentation::point_literal(b"language.project_entries"),
    instrumentation::point_literal(b"language.project"),
    instrumentation::point_literal(b"language.project.resolve"),
    instrumentation::point_literal(b"language.project.file_entries"),
    instrumentation::point_literal(b"language.project.file_rows"),
];

/// Builds a `WalkRequest` with `alpha beta` sample bytes.
fn walk_req(path: &str, file: u32) -> WalkRequest<'_> {
    WalkRequest {
        path: SourcePath::from(path),
        file: FileId::from(file),
        source: ByteSlice::from(&b"alpha beta"[..]),
        fields: FieldRequest::Unwanted,
        fills: FillDemand::Unwanted,
    }
}

/// Validates and releases a filled table writer back to `store`.
fn release_filled<T>(store: &mut T, writer: T::Filler)
where
    T: Tables,
{
    let slot = writer.filled().expect("valid fill");
    let tbl = store.bound(&slot);
    store.release(tbl);
}

/// Fills `relation` into `store`, asserts `expected`, and releases the bound table when answered.
fn fill_and_check<T, F>(
    store: &mut T,
    shape: &T::Prepared,
    file: &mut NumberedFile<'_>,
    facts: &mut F,
    relation: Relation,
    expected: &FactAnswer,
) where
    T: Tables,
    F: FactSource,
{
    let mut writer = store.write_filled(shape);
    let answer = F::Fill::from((facts, &mut writer)).fill_exists(relation, file.fact_words);
    assert_eq!(&answer, expected, "fill answer for {relation:?}");
    if matches!(answer, FactAnswer::Answered(_)) {
        release_filled(store, writer);
    }
}

struct Bound<'a, C, F>(&'a mut C, &'a mut F);
impl<'a, C, F> From<(&'a mut C, &'a mut F)> for Bound<'a, C, F> {
    fn from((consumer, facts): (&'a mut C, &'a mut F)) -> Self {
        Self(consumer, facts)
    }
}
struct OnFile(Bytes);
impl Default for OnFile {
    fn default() -> Self {
        Self(Bytes::empty())
    }
}
impl NumberedConsumer for OnFile {
    type Session<'a, F>
        = Bound<'a, Self, F>
    where
        Self: 'a,
        F: FactSource + 'a;
}
impl<F: FactSource> ConsumeServicePort for Bound<'_, OnFile, F> {
    fn consume(self, mut file: NumberedFile<'_>, _: &mut Symbols) {
        let mut store = store_table::open_worker(Off);
        let fn_shape = store.prepare(&crate::catalog::new(Relation::Function));
        let comment_shape = store.prepare(&crate::catalog::new(Relation::Comment));
        let tag = walk_fixture::fixture_tag();
        let tag_shape = store.prepare(&walk_fixture::named_shape(tag));
        assert_eq!(file.words.len(), 3_usize, "token words populated");
        self.0.0 = file.notes.clone();
        let asked = FactAnswer::Answered(FillExtent::Asked);
        let refused = FactAnswer::Refused(AbsenceCause::NoSuchConstruct);
        fill_and_check(
            &mut store,
            &fn_shape,
            &mut file,
            &mut *self.1,
            Relation::Function,
            &asked,
        );
        fill_and_check(
            &mut store,
            &comment_shape,
            &mut file,
            &mut *self.1,
            Relation::Comment,
            &refused,
        );

        let mut tag_fill = store.write_filled(&tag_shape);
        let named_req = NamedRequest {
            relations: &[tag],
            words: file.named_words,
        };
        let replies = F::Named::from((self.1, &mut [&mut tag_fill][..])).named(named_req);
        assert_eq!(replies.0, vec![Ok(FileRows::Complete)], "named fills");
        release_filled(&mut store, tag_fill);
    }
}
/// Runs walk, `token_words`, notes, catalog fills, and named fills on `connection`, returning written notes.
fn exercise_walk_points<W, P>(connection: &LanguageConnection<W, P>, symbols: &mut Symbols) -> Bytes
where
    W: WalkEngine,
{
    let mut reader = connection.as_ref().walk.open();
    let request = walk_req("src/main.fx", 1_u32);
    let mut on_file = OnFile::default();
    <W::Reader<'_> as NumberedReader>::Session::from((&mut reader, &mut on_file))
        .visit(
            VisitRequest {
                request,
                naming: LanguageNaming::Detected,
                notes: NoteRequest::Wanted,
                words: WordRequest::Wanted,
            },
            symbols,
        )
        .expect("walk visit succeeds");
    let notes = on_file.0;
    let got_notes = <&[u8]>::from(ByteSlice::from(&notes));
    assert_eq!(got_notes, b"fixture:src/main.fx", "notes written");
    notes
}

/// Runs `file_entries`, `file_rows`, `project_entries`, and `project` on `connection` through `LanguagePort`.
fn exercise_project_points<W, P>(
    connection: LanguageConnection<W, P>,
    notes_bytes: Bytes,
    kit: PointLog,
    symbols: &mut Symbols,
) where
    W: WalkEngine,
    P: ProjectEngine,
{
    let main_fx = FilePath::from("src/main.fx".to_owned());
    let root = RootPath::from("/repo".to_owned());
    let search_scope = ProjectSearchScope::Undeclared;
    let given_inventory = GivenProjectInventory::empty();
    let obs = ObservedEntries::empty();
    let files = [main_fx];
    let raw_notes = [ByteSlice::from(&notes_bytes)];
    let wanted = [Relation::WorkspaceMember];
    let raw = ProjectRequest {
        root: &root,
        repository: Repository::Given,
        search_scope: &search_scope,
        given_inventory: &given_inventory,
        observed_entries: &obs,
        manifests: &[],
        files: &files,
        notes: &raw_notes,
        wanted: &wanted,
    };
    let (mut entries, mut rows) = (ProjectEntries::empty(), ProjectFileRows::empty());
    let (proj, fid) = (&connection.as_ref().project, FileId::from(1_u32));
    proj.file_entries(&raw, fid, &notes_bytes, &mut entries);
    assert_eq!(entries.0.len(), 1_usize, "file_entries appended");
    let resolved = proj
        .file_rows(
            &raw,
            fid,
            &notes_bytes,
            &obs,
            project_rows::types::ProjectOutput {
                symbols,
                rows: &mut rows,
            },
        )
        .expect("file_rows resolves");
    assert!(resolved.refused.is_empty(), "file_rows had no refusals");

    let port = language_port::factory::new(
        languages::factory::new(
            Languages(vec![connection]),
            vocabulary::factory::new(kit.clone()),
            kit.clone(),
        ),
        project_rows::factory::new(kit.clone()),
        kit,
    );
    let manifests = [ManifestFile {
        path: FilePath::from("fixture.toml".to_owned()),
        text: ManifestText::from("ok".to_owned()),
    }];
    let notes = [FileNote::Written {
        language: LanguageNumber::from(0_u32),
        notes: notes_bytes,
    }];
    let to_read = ProjectToRead {
        root: &root,
        repository: Repository::Given,
        search_scope: &search_scope,
        given_inventory: &given_inventory,
        observed_entries: &obs,
        manifests: &manifests,
        files: &files,
        notes: &notes,
        wanted: &wanted,
    };
    let got_entries = port.project_entries(&to_read);
    assert!(!got_entries.0.is_empty(), "project_entries returned");
    let mut sink = ProjectRowSink::default();
    let mut batch = ProjectFileRows::empty();
    let answer = port
        .project(
            &to_read,
            project_rows::types::ProjectOutput {
                symbols,
                rows: &mut batch,
            },
        )
        .expect("ok");
    let _delivered = Delivery::from((&mut batch, &mut sink));
    assert!(answer.refused.is_empty(), "no refusals");
    assert_eq!(sink.members().len(), 1_usize, "wrote one member row");
}

#[test]
fn language_enters_every_point() {
    let kit = PointLog::default();
    let connection = crate::subject::link!(
        "fixture",
        walk: FixtureWalk::factory(kit.clone(),crate::fixture_symbols::new(kit.clone())),
        project: FixtureProject::primary(ProjectMode::Normal),
        dictionaries: crate::fixture_symbols::new(kit.clone()),
        cells: connection_factory::cells(),
        catalog:crate::fixture_terms::catalog(kit.clone()),description:crate::numbering::description(kit.clone()),
        instruments: kit.clone(),
        register: &mut ryo_language::walk::concepts::registrar::factory::new(token_words::factory::new(crate::author_fixture::table(),kit.clone()),crate::fixture_trees::new(Off),kit.clone()),
    )
    .expect("fixture language links");

    let mut symbols = Symbols::empty();
    let collected = exercise_walk_points(&connection, &mut symbols);
    exercise_project_points(connection, collected, kit.clone(), &mut symbols);

    kit.assert_all_balanced();
    for point in REQUIRED_POINTS {
        let (enters, leaves) = kit.pair(point);
        assert!(enters > 0_usize, "point {point:?} never entered");
        assert_eq!(enters, leaves, "point {point:?} unbalanced");
    }
    macro_rules! pair {
        ($p:literal, $o:literal) => {
            (instrumentation::point_literal($p), outcome_literal($o))
        };
    }
    for (point, outcome) in [
        pair!(b"language.walk", b"walked"),
        pair!(b"language.fill.function", b"written"),
        pair!(b"language.fill.comment", b"absent"),
        pair!(b"language.project.resolve", b"resolved"),
    ] {
        assert_eq!(kit.outcomes(point), vec![outcome], "outcome {point:?}");
    }
}

#[test]
fn multi_language_linking_and_shared_skips() {
    let kit = PointLog::default();
    let first = crate::subject::link!(
        "alpha",
        walk: FixtureWalk::factory(kit.clone(),crate::fixture_symbols::new(kit.clone())),
        project: FixtureProject::primary(ProjectMode::Normal),
        dictionaries: crate::fixture_symbols::new(kit.clone()),
        cells: connection_factory::cells(),
        catalog:crate::fixture_terms::catalog(kit.clone()),description:crate::numbering::description(kit.clone()),
        instruments: kit.clone(),
        route: connection_factory::Choice::First,
        register: &mut ryo_language::walk::concepts::registrar::factory::new(token_words::factory::new(crate::author_fixture::table(),kit.clone()),crate::fixture_trees::new(Off),kit.clone()),
    )
    .expect("alpha links");
    let second = crate::subject::link!(
        "beta",
        walk: SecondWalk::factory(kit.clone()),
        project: FixtureProject::secondary(ProjectMode::Normal),
        dictionaries: crate::fixture_symbols::new(kit.clone()),
        cells: connection_factory::cells(),
        catalog:crate::fixture_terms::catalog(kit.clone()),description:crate::numbering::description(kit.clone()),
        instruments: kit.clone(),
        route: connection_factory::Choice::Second,
        register: &mut ryo_language::walk::concepts::registrar::factory::new(token_words::factory::new(crate::author_fixture::table(),kit.clone()),crate::fixture_trees::new(Off),kit.clone()),
    )
    .expect("beta links");

    let languages = languages::factory::new(
        Languages(vec![first, second]),
        vocabulary::factory::new(kit.clone()),
        kit.clone(),
    );
    for (path, expected) in [
        ("a.fx", Recognition::Reads),
        ("b.sec", Recognition::Reads),
        ("c.txt", Recognition::Declines),
    ] {
        let got = languages.reads(SourcePath::from(path));
        assert_eq!(got, expected, "reads({path})");
    }

    let skipped = languages.skipped();
    let alpha = LanguageName::from("alpha".to_owned());
    let beta = LanguageName::from("beta".to_owned());
    for (dir, expected, label) in [
        (&SHARED_SKIP, vec![&alpha, &beta], "shared skip lists both"),
        (&FIXTURE_SKIP, vec![&alpha], "fixture skip"),
        (&SECOND_SKIP, vec![&beta], "second skip"),
    ] {
        let got = skipped
            .ranges
            .get(dir)
            .map(|&(start, len)| &skipped.owners[start..start + len]);
        assert_eq!(got, Some(expected.as_slice()), "{label}");
    }

    let port = language_port::factory::new(languages, project_rows::factory::new(kit.clone()), kit);
    assert_eq!(port.connections().len(), 2_usize, "two linked connections");
    assert_eq!(port.linked().0.len(), 2_usize, "two linked names");
    assert_eq!(
        port.kind_vocabularies().0.len(),
        2_usize,
        "two vocabularies"
    );
    let sub = FilePath::from(format!("sub/{}", <&str>::from(FIXTURE_MANIFEST)));
    let got_sub = port.reads_manifest(&sub);
    assert_eq!(got_sub, ManifestReading::Read, "basename recognized");
    let got_unk = port.reads_manifest(&FilePath::from("unknown.yaml".to_owned()));
    assert_eq!(got_unk, ManifestReading::NotRead, "unknown declined");
    let reason = |code: u8, text: &'static str| UnknownName {
        reason: UnknownReason::from(code),
        text: ReasonName::from(text),
    };
    let expected = vec![
        reason(1_u8, "unresolved-symbol"),
        reason(2_u8, "shared-reason"),
        reason(3_u8, "second-only"),
    ];
    assert_eq!(port.unknown_reasons().0, expected, "reasons deduplicated");
}

/// Consumer asserting fixed-word ids match interning of the same names on every file visit.
struct FixedCheck<D> {
    dictionaries: D,
    /// Expected id of `"pub"`.
    expected_pub: TextId,
    /// Expected id of the second fixed word.
    expected_other: TextId,
    /// Text of the second fixed word.
    other_text: &'static [u8],
}

impl<D: Dictionaries> NumberedConsumer for FixedCheck<D> {
    type Session<'a, F>
        = Bound<'a, Self, F>
    where
        Self: 'a,
        F: FactSource + 'a;
}
impl<D: Dictionaries, F: FactSource> ConsumeServicePort for Bound<'_, FixedCheck<D>, F> {
    fn consume(self, file: NumberedFile<'_>, _: &mut Symbols) {
        let got_pub = self
            .0
            .dictionaries
            .intern(file.fact_words, TextBytes::from(&b"pub"[..]));
        let got_other = self
            .0
            .dictionaries
            .intern(file.fact_words, TextBytes::from(self.0.other_text));
        let transient = self
            .0
            .dictionaries
            .intern(file.fact_words, TextBytes::from(&b"ephemeral"[..]));
        assert_eq!(got_pub, self.0.expected_pub, "pub fixed word stays stable");
        assert_eq!(got_other, self.0.expected_other, "other word stays stable");
        assert_ne!(transient, self.0.expected_pub, "file words follow fixed");
    }
}

/// Walks file `index` at `path` on `reader` with `check` under empty needs.
fn visit_fixed<R>(
    reader: &mut R,
    path: &str,
    index: u32,
    ctx: &mut (NoProject, Symbols),
    check: &mut FixedCheck<impl Dictionaries>,
) where
    R: TypedReader,
{
    let req = walk_req(path, index);
    R::Session::from((reader, check))
        .visit(
            VisitRequest {
                request: req,
                naming: LanguageNaming::Detected,
                notes: NoteRequest::Unwanted,
                words: WordRequest::Unwanted,
            },
            &mut ctx.1,
        )
        .expect("language walks");
}

#[test]
fn fixed_words_remain_stable_across_files_and_languages() {
    let kit = PointLog::default();
    let provider_a = FixtureWalk::factory(kit.clone(), crate::fixture_symbols::new(kit.clone()));
    let provider_b = SecondWalk::factory(kit.clone());
    let vocab_a = Fillers::vocabulary(&provider_a.worker());
    let vocab_b = Fillers::vocabulary(&provider_b());
    let first = crate::numbering::new(
        provider_a,
        crate::fixture_symbols::new(kit.clone()),
        || token_words::factory::new(crate::author_fixture::table(), kit.clone()),
        kit.clone(),
        crate::fixture_trees::new(kit.clone()),
        connection_factory::cells(),
    )
    .expect("first");
    let second = crate::numbering::new(
        provider_b,
        crate::fixture_symbols::new(kit.clone()),
        || token_words::factory::new(crate::author_fixture::table(), kit.clone()),
        kit.clone(),
        crate::fixture_trees::new(kit.clone()),
        connection_factory::cells(),
    )
    .expect("second");

    let pub_a = fixed::factory::new(Off).fixed(&vocab_a.fixed, FixedWord::from(0_u32));
    let fn_a = fixed::factory::new(Off).fixed(&vocab_a.fixed, FixedWord::from(1_u32));
    let let_b = fixed::factory::new(Off).fixed(&vocab_b.fixed, FixedWord::from(0_u32));
    let pub_b = fixed::factory::new(Off).fixed(&vocab_b.fixed, FixedWord::from(1_u32));
    assert_ne!(pub_a, pub_b, "independent fixed word numbering");

    let (mut r_a, mut r_b) = (first.open_typed(), second.open_typed());
    let mut ctx = (NoProject::undeclared(), Symbols::empty());
    let mut check_a = FixedCheck {
        dictionaries: crate::fixture_symbols::new(Off),
        expected_pub: pub_a,
        expected_other: fn_a,
        other_text: b"fn",
    };
    let mut check_b = FixedCheck {
        dictionaries: crate::fixture_symbols::new(Off),
        expected_pub: pub_b,
        expected_other: let_b,
        other_text: b"let",
    };

    for index in 0_u32..3_u32 {
        visit_fixed(&mut r_a, "f.fx", index, &mut ctx, &mut check_a);
        visit_fixed(&mut r_b, "f.sec", index, &mut ctx, &mut check_b);
    }
}
