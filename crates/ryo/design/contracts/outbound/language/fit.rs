// Compile probes of outbound/language: its listed interface used the way the moved code and its callers use it.
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use ryo_language::contract::{Collect, ManifestDir, WalkAllocations};
use ryo_language::domain::connection::interface::Connection as _;
use ryo_language::inbound::use_cases::project::interface::ProjectUseCase;
use ryo_language::inbound::use_cases::walk::interface::WalkUseCase;
use ryo_language::{
    ByteSlice, Bytes, ConnectionService, FactAnswer, FieldRequest, FileFacts, FileProject, FileVisit, FillExtent,
    Fillers, FixedNamesError, KeyedFillItem, LanguageBuild, LanguageConnection, LanguageNaming, LanguagePoint,
    LinkedProject, NoteRequest, NumberedWalk, ObservedEntries, ObservedEntryState, ProjectEntries, ProjectError,
    ProjectRequest, ProjectSearchScope, RelationNeeds, Resolved, SkippedDirectory, SourcePath, Symbols, WalkError,
    WalkRequest,
};
use ryo_measure::{Instruments, InstrumentsOff, PointName, RecordingInstruments};
use ryo_operators::{Demand, RenderOutcome, RenderRequest};
use ryo_relations::{FileId, Relation, Rows};
use ryo_symbols::Dictionary;
use ryo_table::{CellWord, ColumnNumber, TableFill};
use ryo_tree::{FileTree, FileTreeWriter};

/// The fixture language's per-file state: the finished tree it read, the file's bytes and the model its fills build on
/// first need, borrowed from the walk's scratch (mirrors `let mut file = TomlFile { syntax: Syntax { table, .. },
/// model: &mut scratch.model, .. };` @2a207464c:crates/ryo/languages/toml/src/inbound/contracts/walk/contract.rs:59).
struct ProbeFile<'f> {
    /// The tree the walk wrote and finished.
    tree: &'f FileTree,
    /// The file's bytes.
    source: &'f [u8],
    /// The model a fill builds on first need, kept in the walk's scratch across files.
    model: &'f mut Vec<u32>,
}

/// Finding 2 and ledger L52 (proof): a language makes a file's words with no loaded programs through `ryo_language`
/// alone (mirrors `let mut words = base_words(checked(&[]).expect("no fixed names"));`
/// @2a207464c:crates/ryo/languages/python/src/fixtures/walking.rs:356).
fn empty_words() -> Dictionary {
    let base: ryo_language::FrozenDictionary = ryo_language::FrozenDictionary::default();
    base.layer()
}

/// Ledger L52 (proof, the listing's own line).
fn d() -> ryo_language::FrozenDictionary {
    ryo_language::FrozenDictionary::default()
}

/// Finding 2 and ledger L52: a whole-relation demand is written through `ryo_language::ColumnSet` (mirrors
/// `Wanted::Whole` @2a207464c:crates/ryo/crates/executor/src/reader_run/packet.rs:210).
fn whole(columns: &[ColumnNumber]) -> Demand {
    Demand::Columns(ryo_language::ColumnSet(columns.into()))
}

/// Ledger L81 (operators' request R-OP-5): a text the language cannot prove is answered with relations'
/// `UnknownReason` handed over by its number through `ryo_language` alone, so operators prints build 139's refusal
/// (mirrors `l::RenderOutcome::Unsupported(reason) => Err(format!("unresolved render in {context}: {}", reason.0)),`
/// @2a207464c:crates/ryo/crates/executor/src/reader_run/packet.rs:484).
fn unprovable(reason: ryo_relations::UnknownReason) -> ryo_operators::RenderOutcome {
    ryo_operators::RenderOutcome::Unsupported(ryo_language::RenderReason::from(u8::from(reason)))
}

/// Finding 20, syntax_error/item.rs:36 and facts/service.rs:317-341. The filled diagnostic relation
/// writes through the caller’s typed sink from the file’s tree, id and dictionary.
fn diagnostics(
    tree: &FileTree,
    file: FileId,
    words: &mut Dictionary,
    rows: &mut impl Rows<ryo_relations::syntax_error::SyntaxErrorRow>,
) {
    ConnectionService::default().syntax_error_rows(tree, file, words, rows);
}

/// Walk placement and the borrowed file-source contract, toml walk/contract.rs:59-69.
/// The real walk's file state stays borrowed through the callback on the finished caller-owned writer.
fn lend_walk<W, I>(
    request: WalkRequest<'_>,
    writer: &mut FileTreeWriter<'_>,
    model: &mut Vec<u32>,
    instruments: &I,
    visit: &mut dyn FileVisit,
) where
    W: WalkUseCase + for<'f> Fillers<File<'f> = ProbeFile<'f>>,
    I: Instruments,
{
    let tree = writer.finished();
    let bytes: &[u8] = request.source.into();
    let mut state = ProbeFile {
        tree,
        source: bytes,
        model,
    };
    let mut facts = ConnectionService::default().file_source::<W, I>(&mut state, instruments);
    visit.visit(FileFacts {
        tree,
        source: bytes.into(),
        file: request.file,
        path: request.path,
        facts: &mut facts,
    });
}

/// Finding 20, fillers/service.rs:93. Dispatch a declared key and a whole fill through the actual service.
fn dispatch_key<K: KeyedFillItem>(
    file: &mut <K::Walk as Fillers>::File<'_>,
    words: &mut Dictionary,
    key: CellWord,
    column: ColumnNumber,
    rows: &mut impl Rows<<K::Relation as ryo_relations::RelationsItem>::Row>,
) where
    ryo_relations::CatalogMembership: From<[K::Relation; 0]>,
{
    let service = ConnectionService::default();
    let _ = service.filled_keyed::<K>(file, words, &Demand::Key { column, key }, rows);
    let _ = service.filled::<K>(file, words, &Demand::Exists, rows);
}

/// Finding 8, project/use_case.rs:13-50. Exercise the manifest-only fixture with an injected writer.
fn manifest_only<P: ProjectUseCase>(
    project: &P,
    request: &ProjectRequest,
    bytes: &Bytes,
    observed: &ObservedEntries,
    collector: &mut Collect,
) -> Result<Resolved, ProjectError> {
    let mut symbols = Symbols::default();
    let mut entries = ProjectEntries(Vec::new());
    let file = FileId::from(0);
    project.file_entries(request, file, bytes, &mut entries);
    assert!(entries.0.is_empty());
    let answer = project.file_rows(request, file, bytes, observed, &mut symbols, collector);
    assert!(matches!(answer, Err(ProjectError::Unsupported)));
    collector.clear();
    ryo_language::contract::project_rows(project, request, &mut symbols, collector)
}

/// Ledger L53 (consumer form) and decision 13: a language's `linked` takes the kit, propagates the fixed-name refusal
/// with `?` and builds the connection as `link!` expands (mirrors `$crate::languages::link($name, ...)`
/// @2a207464c:crates/ryo/crates/sdk/src/resources/languages/macros/link.rs:30).
fn linked<W: WalkUseCase, P: ProjectUseCase + 'static, I: Instruments>(
    walk: W,
    project: P,
    instruments: I,
) -> Result<LanguageConnection, FixedNamesError> {
    let walk = NumberedWalk::new(walk, instruments.clone())?;
    let project = LinkedProject::new(project, instruments);
    Ok(LanguageConnection::new(
        ryo_relations::LanguageName("probe".into()),
        LanguageBuild("0.0.0".into()),
        walk,
        project,
    ))
}

/// Ledger L53 (proof): the fixed-name refusal prints (mirrors `#[error("the fixed name at place {} is stated before, at
/// place {}", .again.0, .first.0)]` @2a207464c:crates/ryo/crates/language/src/domain/fixed_names/errors.rs:30).
fn e(x: &FixedNamesError) -> String {
    x.to_string()
}

/// Finding 6: a failed visit is every rule's refusal, worded by the error's own text (mirrors `|e| e.to_string());`
/// @2a207464c:crates/ryo/crates/executor/src/check_session.rs:1641).
fn refusal(error: WalkError) -> String {
    error.to_string()
}

/// inbound/lint's view of the project for a file's named read, over the corpus memo: a shared observation map behind a
/// lock (mirrors `impl l::FileProject for Environment {` @2a207464c:crates/ryo/crates/executor/src/check_session/project.rs:629).
struct LintProject {
    /// What the corpus observed of each path, shared by every worker.
    observed: Arc<Mutex<HashMap<PathBuf, ObservedEntryState>>>,
    /// The host's declared search scope.
    scope: ProjectSearchScope,
}

impl FileProject for LintProject {
    fn entry(&self, path: &Path) -> ObservedEntryState {
        let observed = self.observed.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        observed.get(path).copied().unwrap_or(ObservedEntryState::Unknown)
    }
    fn search_scope(&self) -> &ProjectSearchScope {
        &self.scope
    }
}

/// A test's visit that fills one relation through the lent `FactSource` into the kit's `Collect`.
struct FillOnVisit {
    /// The kit's sink, made over ryo_table's fixture store handed in (finding 16).
    collect: Collect,
    /// The file's own words, a layer over an empty base.
    words: Dictionary,
    /// What each fill answered.
    answers: Vec<String>,
}

impl FileVisit for FillOnVisit {
    fn visit(&mut self, file: FileFacts<'_>) {
        let answer = file.facts.fill(
            Relation::SyntaxError,
            &Demand::Exists,
            &mut self.words,
            self.collect.fill(Relation::SyntaxError),
        );
        self.answers.push(match answer {
            FactAnswer::Answered(extent) => format!("{extent:?}"),
            FactAnswer::Partial(_) => String::from("partial"),
            FactAnswer::Refused(cause) => format!("{cause:?}"),
        });
    }
}

/// Finding 16: the kit's `Collect` is handed its store (mirrors `let (mut table, mut symbols, mut out) =
/// (Elements::default(), Symbols::default(), Collect::default());` @f4ae3bd802:crates/ryo/crates/language/src/inbound/use_cases/parse/fixtures/samples.rs:35).
fn fill_on_visit() -> FillOnVisit {
    FillOnVisit {
        collect: Collect::new(ryo_language::CountingStore::new()),
        words: empty_words(),
        answers: Vec::new(),
    }
}

/// application/execute's per-file crossing: one reader per worker, one visit per file, and the lent file's facts filled
/// with its own words while both are borrowed from one `NumberedFile` (mirrors `reader.visit(request, &requested,
/// &demand.named, source.environment.as_deref().map(|e| e as &dyn l::FileProject), ..)`
/// @2a207464c:crates/ryo/crates/executor/src/check_session.rs:1621).
fn execute_visit(
    connection: &LanguageConnection,
    project: &LintProject,
    tree: &mut FileTree,
    out: &mut dyn TableFill,
) -> Result<Vec<String>, WalkError> {
    let mut reader = connection.walk().open();
    let mut symbols = Symbols::default();
    let mut answers = Vec::new();
    let request = WalkRequest {
        path: SourcePath::from("a.walk"),
        file: FileId::from(0),
        source: ByteSlice::from(b"one two".as_slice()),
        naming: LanguageNaming::Detected,
        notes: NoteRequest::Unwanted,
        fields: FieldRequest::Unwanted,
    };
    let demand = whole(&[ColumnNumber::from(0), ColumnNumber::from(1)]);
    reader.visit(
        request,
        RelationNeeds(&[Relation::SyntaxError]),
        &[],
        project,
        tree,
        &mut symbols,
        &mut |file, _symbols| {
            let answer = file
                .facts
                .fill(Relation::SyntaxError, &demand, file.fact_words, &mut *out);
            answers.push(format!("{}", matches!(answer, FactAnswer::Answered(FillExtent::Asked))));
        },
    )?;
    Ok(answers)
}

/// Finding 3 and ledger L59: a test's recording adapter reaches the projection point through the kit's projecting
/// entry (mirrors `routes_frozen(linked, manifest_dir, language)` @2a207464c:crates/ryo/crates/sdk/src/resources/languages/contract.rs:172).
fn projection_is_entered(connection: &LanguageConnection, collector: &mut Collect) -> bool {
    let recording = RecordingInstruments::new();
    ryo_language::contract::routes_frozen(connection, ManifestDir::literal(b"."), connection.name(), &recording, collector);
    let projected = connection.walk().projections();
    !projected.is_empty()
        && projected
            .iter()
            .all(|relation| u64::from(recording.enters(PointName::from(LanguagePoint::Projection(*relation)))) > 0)
}

/// Finding 5 and ledger L59: the integration targets link the crate's fixture language through its public fixture
/// factory and count its walk's allocations (mirrors `ryo::languages::contract::allocations_of_linked(&linked, ..)`
/// @f4ae3bd802:crates/ryo/languages/python/tests/allocation.rs:9).
fn fixture_allocations(
    library: &mut impl FnMut(&ryo_language::SourceFile) -> Result<(), WalkError>,
    collector: &mut Collect,
) -> Result<(), FixedNamesError> {
    let connection = ryo_language::inbound::use_cases::walk::fixtures::linked(InstrumentsOff::new())?;
    let WalkAllocations(samples) =
        ryo_language::contract::allocations_of_linked(&connection, ManifestDir::literal(b"."), library, collector);
    for sample in samples {
        assert!(sample.walked <= sample.parser);
    }
    Ok(())
}

/// Ledger L67 (proof, the call form the listing gives): the points test checks every point through measure's concept
/// path and this crate's re-export (mirrors the tool contract's `reports_every_point`
/// @2a207464c:crates/ryo/crates/values/src/profile.rs:113).
fn every_point_reported(recording: &RecordingInstruments, walk: &dyn ryo_language::WalkEngine, fills: &[Relation]) {
    let mut points = vec![
        LanguagePoint::Vocabulary,
        LanguagePoint::Open,
        LanguagePoint::Walk,
        LanguagePoint::WalkSyntax,
        LanguagePoint::WalkTree,
        LanguagePoint::WalkModel,
        LanguagePoint::WalkRecognize,
        LanguagePoint::Consume,
        LanguagePoint::TokenWords,
        LanguagePoint::Notes,
        LanguagePoint::Named,
        LanguagePoint::Project,
        LanguagePoint::ProjectEntries,
        LanguagePoint::ProjectResolve,
        LanguagePoint::ProjectFileRows,
        LanguagePoint::ProjectFileEntries,
        LanguagePoint::ProjectContext,
        LanguagePoint::ProjectManifest,
        LanguagePoint::ProjectSpread,
        LanguagePoint::OpenLayer,
        LanguagePoint::WalkClear,
        LanguagePoint::VocabularyFreeze,
        LanguagePoint::WalkWriter,
        LanguagePoint::WalkFinished,
    ];
    points.extend(walk.projections().iter().copied().map(LanguagePoint::Projection));
    points.extend(fills.iter().copied().map(LanguagePoint::Fill));
    let points: Vec<_> = points.into_iter().map(PointName::from).collect();
    ryo_measure::reports_every_point(&recording.events(), &points);
    ryo_language::reports_every_point(&recording.events(), &points);
}

/// Ledger L12 (proof): the no-span sentinel sits beside `ByteSpan` (mirrors `pub const NO_SPAN: Span`
/// @2a207464c:crates/ryo/crates/relations/src/domain/relations/constants.rs:181).
const S: ryo_table::ByteSpan = ryo_table::NO_SPAN;

/// Ledger L74 (proof): the moved symbol table reads the cross-file name's place (mirrors `CROSS_PLACE`
/// @2a207464c:crates/ryo/crates/language/src/domain/symbols/service.rs:94).
fn cross() -> u32 {
    let _ = ryo_relations::CROSS_FILE;
    ryo_relations::CROSS_PLACE.into()
}

/// A callback for the catalog's family macro (ledger L19).
macro_rules! count_relations {
    ($( $group:ident { $( $item:ident $module:ident $row:ident $column:ident ; )* } )+) => {
        $( $( const _: fn() = || {
            let _: ryo_relations::CatalogMembership = ([] as [ryo_relations::$module::$item; 0]).into();
        }; )* )+
    };
}

ryo_relations::each_relation!(count_relations);
count_relations! { syntax { SyntaxChild syntax_child SyntaxChildRow SyntaxChildColumn ; } }

/// Ledger L11 (languages' request R-LANGS-1): a language's table laws compare `presence_of(..)` with `Presence::Present`
/// through `ryo_language` alone (mirrors python's table laws, 2a207464c:crates/ryo/languages/python/src/fixtures/table_laws.rs:144).
fn present(answer: ryo_language::Presence) -> bool {
    answer == ryo_language::Presence::Present
}

/// Finding 1, sdk/domain/language/types.rs:187. Both authors occupy the ordered directory entry.
fn shared_directory(first: &LanguageConnection, second: &LanguageConnection) {
    let key = SkippedDirectory::literal(b"vendor");
    let mut skipped = std::collections::BTreeMap::new();
    for link in [first, second] {
        skipped.entry(key).or_insert_with(Vec::new).push(link.name());
    }
    let links = ryo_language::Languages(vec![first.clone(), second.clone()]);
    assert_eq!(links.skipped().get(&key), skipped.get(&key));
}

/// Findings 3 and 15, packet.rs:477-484 and finish.rs:2359-2362. Only a successful id is translated.
fn render_row(
    source: &mut dyn ryo_language::FactSource,
    request: RenderRequest<'_>,
    file: &mut Dictionary,
    run: &mut Dictionary,
) -> Result<RenderOutcome, WalkError> {
    use ryo_symbols::{Intern, Lookup};
    let outcome: RenderOutcome = source.render(request, file)?;
    Ok(match outcome {
        RenderOutcome::Rendered(word) => RenderOutcome::Rendered(run.intern(file.text(word))),
        other => other,
    })
}

/// Finding 4, sdk/resources/languages/contract.rs:193-194. Record then verify the same corpus.
fn corpus_round_trip(
    link: &LanguageConnection,
    roots: ryo_language::contract::CorpusRoots,
    name: ryo_language::contract::CorpusName,
    reason: ryo_language::contract::RecordReason,
    collector: &mut Collect,
) {
    use ryo_language::contract::{record_routes_corpus, routes_corpus_frozen};
    let kit = RecordingInstruments::new();
    ryo_language::contract::record_routes(link, ManifestDir::literal(b"."), link.name(), reason.clone(), &kit, collector);
    record_routes_corpus(
        link,
        ManifestDir::literal(b"."),
        link.name(),
        roots.clone(),
        name.clone(),
        reason,
        &kit,
        collector,
    );
    routes_corpus_frozen(link, ManifestDir::literal(b"."), link.name(), roots, name, &kit, collector);
}

/// Finding 6, fixtures/expected.rs:191 and wanted.rs:31-76. Fixture authors use these calls in constant tables.
/// A generic associated constant checks the calls without executing a signature-only stub body.
trait ConstFixture {
    /// The named cell of a constant expected row.
    const NAME: ryo_language::contract::ExpectedText =
        ryo_language::contract::name(ryo_language::contract::ExpectedName::literal(b"name"));
    /// One expected row states its node and flag using the kit's constant vocabulary.
    const ROW: &'static [ryo_language::contract::Want] = &[
        ryo_language::contract::want_node(ryo_language::contract::node(
            ryo_language::contract::NodePlace::from_le_bytes(0_u32.to_le_bytes()),
        )),
        ryo_language::contract::want_flag(ryo_language::contract::ExpectedFlag::TRUE),
    ];
}

/// Findings 8 and 10, project/fixtures/contract.rs:44 and parse/fixtures/judging.rs:101.
/// Forward the supplied collector, then order expected rows and compare the full reading.
fn judge_project<P: ProjectUseCase>(
    project: &P,
    collector: &mut Collect,
    actual: ryo_language::contract::Reading,
    expected: &ryo_language::contract::Reading,
    rows: &[ryo_language::contract::ExpectedCells],
) {
    ryo_language::contract::project(project, collector);
    let mut sorted = rows.to_vec();
    sorted.sort();
    assert!(sorted.windows(2).all(|pair| pair[0] <= pair[1]));
    assert_eq!(&actual, expected);
}

/// Finding 17, project_context/service.rs:7-29. Keep input order when forwarding and sort only the lookup batch.
fn ordered_receipt(inventory: Arc<ryo_language::GivenProjectInventory>, context: &impl ryo_language::ProjectContext) {
    let owned: ryo_language::GivenProjectInventory = inventory.as_ref().clone();
    let batch = ObservedEntries::new(owned.entries);
    let receipt = context.receipt(&batch.clone());
    assert_eq!(receipt, context.entries(&batch));
    assert!(receipt.windows(2).all(|pair| pair[0].path <= pair[1].path));
}

/// M2.90 and M3.1, python/fixtures/configuration.rs:60-76. Inherited fixtures run the supplied link.
fn inherited_fixture(link: &LanguageConnection, fixtures: &ryo_language::contract::Fixtures, collect: &mut Collect) {
    use ryo_language::contract::{ConfiguredFixture, conformance_with};
    conformance_with(
        link,
        ManifestDir::literal(b"."),
        fixtures,
        &|_| Ok(ConfiguredFixture::Inherit),
        &InstrumentsOff::new(),
        collect,
    );
}

/// M1.2, M1.5, M1.6 and M1.19. The walk uses its caller's kit, named coordinates and tree sets.
fn walk_inputs(raw: u32) -> (ryo_table::Half, ryo_tree::ElementSets) {
    const WALK: PointName = PointName::literal(b"language.walk");
    let _: ryo_measure::Unmeasured = ryo_language::InstrumentsOff::new().enter(WALK);
    (raw.into(), ryo_tree::ElementSets::default())
}

/// M1.25, sdk language vocabulary collection. Cloned vocabulary is independently transferable.
fn copy_vocabularies(vocabularies: &ryo_relations::KindVocabularies) -> ryo_relations::KindVocabularies {
    vocabularies.clone()
}

/// Finding 15, finish.rs:2359-2362. Different existing assignments require re-interning by spelling.
fn separate_render_numbers() {
    use ryo_symbols::{Intern, Lookup, TextBytes};
    let mut file = empty_words();
    let mut run = empty_words();
    let spelling = TextBytes::from(b"result".as_slice());
    let other = TextBytes::from(b"other".as_slice());
    let file_id = file.intern(spelling);
    let occupied = run.intern(other);
    assert_eq!(occupied, file_id);
    let run_id = run.intern(file.text(file_id));
    assert_ne!(run_id, file_id);
    assert_eq!(run.text(run_id), spelling);
}

/// M3.4 and M2.106. Hand borrowed source bytes to a walk and preserve the supplied authority on project input.
fn request_inputs<'a>(mut walk: WalkRequest<'a>, bytes: ByteSlice<'a>, request: &ryo_language::ProjectToRead<'_>) {
    walk.source = bytes;
    let _: &[u8] = walk.source.into();
    let _inventory = (request.repository, request.search_scope, request.given_inventory);
}

/// M1.7 and M1.8: typed file words and render reasons use the owners' reciprocal conversions.
fn check_numbers(raw: u32, reason: u8) {
    let word = ryo_symbols::TextId::from(raw);
    assert_eq!(u32::from(word), raw);
    let code = ryo_language::RenderReason::from(reason);
    assert_eq!(u8::from(code), reason);
}

/// W4, check_session/project.rs:232-233. A project caller owns the sink and consumes successful file output.
fn file_output(
    engine: &dyn ryo_language::ProjectEngine,
    request: &ProjectRequest,
    file: FileId,
    bytes: &Bytes,
    observed: &ObservedEntries,
    symbols: &mut Symbols,
    writer: &mut impl ryo_relations::RowWriter,
) -> Result<Resolved, ProjectError> {
    let mut rows = ryo_language::ProjectFileRows::new();
    let answer = engine.file_rows(request, file, bytes, observed, symbols, &mut rows)?;
    rows.drain_into(writer);
    Ok(answer)
}

/// W5, closed file inventory. Compare both borrowed names without taking either entry out of its slice.
fn same_path(paths: &[SourcePath<'_>], inventory: &[ryo_language::FilePath]) -> bool {
    paths.iter().zip(inventory).all(|(path, file)| path.as_ref() == file.as_ref())
        && paths.len() == inventory.len()
}

/// W4, check_session/project.rs:232. The concrete provider sink accepts every catalog row through static dispatch.
fn project_writer(rows: &mut ryo_language::ProjectFileRows, row: ryo_relations::syntax_error::SyntaxErrorRow) {
    fn emit(writer: &mut impl ryo_relations::RowWriter, row: ryo_relations::syntax_error::SyntaxErrorRow) {
        writer.write(row);
    }
    emit(rows, row);
}

/// W6, core/outbound/language/types.rs:156. Replay can borrow the reply's consulted inventory in place.
fn consulted(answer: &ryo_language::ProjectAnswer) -> &[ryo_language::FilePath] {
    &answer.consulted
}

/// Build 139 fixtures/expected.rs:281-309. Supply typed relation and manifest expectations to conformance.
fn expected_rows_in_conformance(
    link: &LanguageConnection,
    fixtures: &mut ryo_language::contract::Fixtures,
    row: ryo_language::contract::SyntaxChildExpectedRow,
    manifest: ryo_language::contract::ManifestExpected,
    collect: &mut Collect,
) {
    use ryo_language::contract::{conformance, expected_rows};
    let rows = std::slice::from_ref(&row);
    fixtures.relations.push(expected_rows(rows));
    fixtures.manifests.push(manifest.rows(rows));
    conformance(link, ManifestDir::literal(b"."), fixtures, &InstrumentsOff::new(), collect);
}
