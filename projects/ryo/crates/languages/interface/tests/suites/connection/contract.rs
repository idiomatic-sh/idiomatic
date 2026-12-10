//! Instrumentation point coverage, multi-language linking, shared skips, and fixed-word stability (`tests.tsv:94`).

use crate::catalog_shape;
use crate::project_fixture::{FIXTURE_MANIFEST, FixtureProject, ProjectMode, ProjectRowSink};
use crate::recorder::PointLog;
use crate::second_fixture::SecondWalk;
use crate::store_table::open_worker;
use crate::subject::{
    AbsenceCause, ByteSlice, Bytes, Connection as _, ConnectionService, Demand, FactAnswer,
    FactSource, FieldRequest, FileId, FileNote, FilePath, FileRows, FileTree, FillExtent,
    FixedWord, GivenProjectInventory, Intern as _, LanguageConnection, LanguageName,
    LanguageNaming, LanguageNumber, LanguagePort as _, LanguagePortService, Languages,
    ManifestFile, ManifestReading, ManifestText, NamedRequest, NoteRequest, NumberedConsumer,
    NumberedFile, NumberedWalk, ObservedEntries, PointName, ProjectEntries, ProjectFileRows,
    ProjectRequest, ProjectSearchScope, ProjectToRead, ReasonName, Recognition, Relation,
    RelationNeeds, Repository, RootPath, SourcePath, Symbols, TextBytes, TextId, TypedReader,
    UnknownName, UnknownReason, VisitRequest, WalkRequest,
};
use crate::walk_fixture::{
    FIXTURE_SKIP, FixtureWalk, NoProject, SECOND_SKIP, SHARED_SKIP, fixture_tag, named_shape,
};
use instrumentation::{Off, outcome_literal, point_literal};
use ryo_table::Tables;

/// Every `language.*` point emitted during vocabulary load, open, walk, fill, named, notes, `token_words`, consume, and project paths.
const REQUIRED_POINTS: [PointName; 18] = [
    point_literal(b"language.vocabulary"),
    point_literal(b"language.vocabulary.freeze"),
    point_literal(b"language.open"),
    point_literal(b"language.open.layer"),
    point_literal(b"language.walk"),
    point_literal(b"language.walk.clear"),
    point_literal(b"language.walk.writer"),
    point_literal(b"language.token_words"),
    point_literal(b"language.notes"),
    point_literal(b"language.consume"),
    point_literal(b"language.fill.function"),
    point_literal(b"language.fill.comment"),
    point_literal(b"language.named"),
    point_literal(b"language.project_entries"),
    point_literal(b"language.project"),
    point_literal(b"language.project.resolve"),
    point_literal(b"language.project.file_entries"),
    point_literal(b"language.project.file_rows"),
];

/// Builds a `WalkRequest` with `Detected` naming and `alpha beta` sample bytes.
fn walk_req(path: &str, file: u32, notes: NoteRequest) -> WalkRequest<'_> {
    WalkRequest {
        path: SourcePath::from(path),
        file: FileId::from(file),
        source: ByteSlice::from(&b"alpha beta"[..]),
        naming: LanguageNaming::Detected,
        notes,
        fields: FieldRequest::Unwanted,
    }
}

/// Validates and releases a filled table writer back to `store`.
fn release_filled<T>(store: &mut T, writer: T::Filler)
where
    T: Tables,
{
    let slot = store.filled(writer).expect("valid fill");
    let tbl = store.bound(&slot);
    store.release(tbl);
}

/// Fills `relation` into `store`, asserts `expected`, and releases the bound table when answered.
fn fill_and_check<T>(
    store: &mut T,
    shape: &T::Prepared,
    file: &mut NumberedFile<'_>,
    relation: Relation,
    expected: &FactAnswer,
) where
    T: Tables,
{
    let mut writer = store.write_filled(shape);
    let answer = file
        .facts
        .fill(relation, &Demand::Exists, file.fact_words, &mut writer);
    assert_eq!(&answer, expected, "fill answer for {relation:?}");
    if matches!(answer, FactAnswer::Answered(_)) {
        release_filled(store, writer);
    }
}

/// Runs walk, `token_words`, notes, catalog fills, and named fills on `connection`, returning written notes.
fn exercise_walk_points(connection: &LanguageConnection, symbols: &mut Symbols) -> Bytes {
    let mut store = open_worker(Off);
    let fn_shape = store.prepare(&catalog_shape(Relation::Function));
    let comment_shape = store.prepare(&catalog_shape(Relation::Comment));
    let tag = fixture_tag();
    let tag_shape = store.prepare(&named_shape(tag));
    let project = NoProject::undeclared();
    let (mut reader, mut tree) = (connection.walk().open(), FileTree::default());
    let request = walk_req("src/main.fx", 1_u32, NoteRequest::Wanted);
    let needs = RelationNeeds(&[Relation::SyntaxTree, Relation::Function, Relation::Comment]);
    let mut notes = Bytes::default();
    let mut on_file = |mut file: NumberedFile<'_>, syms: &mut Symbols| {
        assert_eq!(file.words.len(), 3_usize, "token words populated");
        notes = file.notes.clone();
        let asked = FactAnswer::Answered(FillExtent::Asked);
        let refused = FactAnswer::Refused(AbsenceCause::NoSuchConstruct);
        fill_and_check(&mut store, &fn_shape, &mut file, Relation::Function, &asked);
        fill_and_check(
            &mut store,
            &comment_shape,
            &mut file,
            Relation::Comment,
            &refused,
        );

        let mut tag_fill = store.write_filled(&tag_shape);
        let named_req = NamedRequest {
            tree: file.tree,
            relations: &[tag],
            request,
            project: &project,
            words: file.named_words,
            symbols: syms,
        };
        let replies = file.facts.named(named_req, &mut [&mut tag_fill]);
        assert_eq!(replies, vec![Ok(FileRows::Complete)], "named fills");
        release_filled(&mut store, tag_fill);
    };
    reader
        .visit(
            VisitRequest {
                request,
                needs,
                named: &[tag],
                project: &project,
            },
            &mut tree,
            symbols,
            &mut on_file,
        )
        .expect("walk visit succeeds");
    let got_notes = <&[u8]>::from(notes.as_slice());
    assert_eq!(got_notes, b"fixture:src/main.fx", "notes written");
    notes
}

/// Runs `file_entries`, `file_rows`, `project_entries`, and `project` on `connection` through `LanguagePort`.
fn exercise_project_points(
    connection: LanguageConnection,
    notes_bytes: Bytes,
    kit: PointLog,
    symbols: &mut Symbols,
) {
    let main_fx = FilePath::from("src/main.fx".to_owned());
    let raw = ProjectRequest {
        root: RootPath::from("/repo".to_owned()),
        repository: Repository::Given,
        search_scope: ProjectSearchScope::Undeclared,
        given_inventory: GivenProjectInventory::default(),
        observed_entries: ObservedEntries::default(),
        manifests: Vec::new(),
        files: vec![main_fx.clone()],
        notes: vec![notes_bytes.clone()],
        wanted: vec![Relation::WorkspaceMember],
    };
    let (mut entries, mut rows, obs) = (
        ProjectEntries::default(),
        ProjectFileRows::default(),
        ObservedEntries::default(),
    );
    let (proj, fid) = (connection.project(), FileId::from(1_u32));
    proj.file_entries(&raw, fid, &notes_bytes, &mut entries);
    assert_eq!(entries.0.len(), 1_usize, "file_entries appended");
    let resolved = proj
        .file_rows(&raw, fid, &notes_bytes, &obs, symbols, &mut rows)
        .expect("file_rows resolves");
    assert!(resolved.refused.is_empty(), "file_rows had no refusals");

    let port = LanguagePortService::new(Languages(vec![connection]), kit);
    let manifests = [ManifestFile {
        path: FilePath::from("fixture.toml".to_owned()),
        text: ManifestText::from("ok".to_owned()),
    }];
    let files = [main_fx];
    let notes = [FileNote::Written {
        language: LanguageNumber::from(0_u32),
        notes: notes_bytes,
    }];
    let wanted = [Relation::WorkspaceMember];
    let to_read = ProjectToRead {
        root: &raw.root,
        repository: Repository::Given,
        search_scope: &raw.search_scope,
        given_inventory: &raw.given_inventory,
        observed_entries: &obs,
        manifests: &manifests,
        files: &files,
        notes: &notes,
        wanted: &wanted,
    };
    let got_entries = port.project_entries(&to_read);
    assert!(!got_entries.0.is_empty(), "project_entries returned");
    let mut sink = ProjectRowSink::default();
    let answer = port.project(&to_read, symbols, &mut sink).expect("ok");
    assert!(answer.refused.is_empty(), "no refusals");
    assert_eq!(sink.members().len(), 1_usize, "wrote one member row");
}

#[test]
fn language_enters_every_point() {
    let kit = PointLog::default();
    let connection = ryo_language::link!(
        "fixture",
        walk: FixtureWalk::new(kit.clone()),
        project: FixtureProject::primary(ProjectMode::Normal),
        instruments: kit.clone(),
    )
    .expect("fixture language links");

    let mut symbols = Symbols::default();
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
            (point_literal($p), outcome_literal($o))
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
    let first = ryo_language::link!(
        "alpha",
        walk: FixtureWalk::new(kit.clone()),
        project: FixtureProject::primary(ProjectMode::Normal),
        instruments: kit.clone(),
    )
    .expect("alpha links");
    let second = ryo_language::link!(
        "beta",
        walk: SecondWalk,
        project: FixtureProject::secondary(ProjectMode::Normal),
        instruments: kit.clone(),
    )
    .expect("beta links");

    let languages = Languages(vec![first, second]);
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
        let got = skipped.get(dir).map(Vec::as_slice);
        assert_eq!(got, Some(expected.as_slice()), "{label}");
    }

    let port = LanguagePortService::new(languages, kit);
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
struct FixedCheck {
    /// Expected id of `"pub"`.
    expected_pub: TextId,
    /// Expected id of the second fixed word.
    expected_other: TextId,
    /// Text of the second fixed word.
    other_text: &'static [u8],
}

impl NumberedConsumer for FixedCheck {
    fn consume<F>(&mut self, file: NumberedFile<'_, F>, _symbols: &mut Symbols)
    where
        F: FactSource,
    {
        let got_pub = file.fact_words.intern(TextBytes::from(&b"pub"[..]));
        let got_other = file.fact_words.intern(TextBytes::from(self.other_text));
        let transient = file.fact_words.intern(TextBytes::from(&b"ephemeral"[..]));
        assert_eq!(got_pub, self.expected_pub, "pub fixed word stays stable");
        assert_eq!(got_other, self.expected_other, "other word stays stable");
        assert_ne!(transient, self.expected_pub, "file words follow fixed");
    }
}

/// Walks file `index` on `reader` with `check` under empty needs.
fn visit_fixed<R>(
    reader: &mut R,
    index: u32,
    ctx: &mut (NoProject, FileTree, Symbols),
    check: &mut FixedCheck,
) where
    R: TypedReader,
{
    let req = walk_req("f.fx", index, NoteRequest::Unwanted);
    reader
        .visit(
            VisitRequest {
                request: req,
                needs: RelationNeeds(&[]),
                named: &[],
                project: &ctx.0,
            },
            &mut ctx.1,
            &mut ctx.2,
            check,
        )
        .expect("language walks");
}

#[test]
fn fixed_words_remain_stable_across_files_and_languages() {
    let first = NumberedWalk::new(FixtureWalk::new(PointLog::default()), Off).expect("first");
    let second = NumberedWalk::new(SecondWalk, Off).expect("second");

    let vocab_a = <FixtureWalk as crate::subject::Fillers>::vocabulary();
    let vocab_b = <SecondWalk as crate::subject::Fillers>::vocabulary();
    let pub_a = ConnectionService.fixed(&vocab_a.fixed, FixedWord::from(0_u32));
    let fn_a = ConnectionService.fixed(&vocab_a.fixed, FixedWord::from(1_u32));
    let let_b = ConnectionService.fixed(&vocab_b.fixed, FixedWord::from(0_u32));
    let pub_b = ConnectionService.fixed(&vocab_b.fixed, FixedWord::from(1_u32));
    assert_ne!(pub_a, pub_b, "independent fixed word numbering");

    let (mut r_a, mut r_b) = (first.open_typed(), second.open_typed());
    let mut ctx = (
        NoProject::undeclared(),
        FileTree::default(),
        Symbols::default(),
    );
    let mut check_a = FixedCheck {
        expected_pub: pub_a,
        expected_other: fn_a,
        other_text: b"fn",
    };
    let mut check_b = FixedCheck {
        expected_pub: pub_b,
        expected_other: let_b,
        other_text: b"let",
    };

    for index in 0_u32..3_u32 {
        visit_fixed(&mut r_a, index, &mut ctx, &mut check_a);
        visit_fixed(&mut r_b, index, &mut ctx, &mut check_b);
    }
}
