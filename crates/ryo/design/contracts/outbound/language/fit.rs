// Compile probes of outbound/language: its listed interface used the way the moved code and its callers use it.
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use ryo_language::domain::connection::interface::Connection as _;
use ryo_language::inbound::use_cases::project::interface::ProjectUseCase;
use ryo_language::inbound::use_cases::walk::interface::WalkUseCase;
use ryo_language::{
    ByteSlice, Bytes, ConnectionService, FactAnswer, FieldRequest, FileFacts, FileProject, FileVisit, FillExtent,
    Fillers, FixedNamesError, KeyedFillItem, LanguageBuild, LanguageConnection, LanguageNaming,
    LinkedProject, NoteRequest, NumberedWalk, ObservedEntries, ObservedEntryState, ProjectEntries, ProjectError,
    ProjectRequest, ProjectSearchScope, RelationNeeds, Resolved, SkippedDirectory, SourcePath, Symbols, WalkError,
    WalkRequest,
};
use ryo_measure::{Instruments, PointName};
use ryo_operators::{Demand, RenderOutcome, RenderRequest};
use ryo_relations::{FileId, Relation, Rows};
use ryo_symbols::Dictionary;
use ryo_table::{CellWord, ColumnNumber, TableFill};
use ryo_tree::{FileTree, FileTreeWriter};

/// Test-local TableFill accepts a column by ownership and lends it back in place.
#[derive(Default)]
struct LocalColumns {
    /// Deposited columns retain their original allocations.
    columns: Vec<Vec<CellWord>>,
    /// Count the calls made to obtain writable columns.
    takes: usize,
}

impl TableFill for LocalColumns {
    fn take(&mut self) -> Vec<CellWord> {
        self.takes += 1;
        Vec::new()
    }

    fn column(&mut self, values: Vec<CellWord>) {
        self.columns.push(values);
    }
}

/// Tracks project row writes and file-scoped refusals for a single visit.
#[derive(Default)]
struct LocalRows {
    /// Count successful row emissions without allocating a second cell representation.
    writes: usize,
    /// Preserve partial reasons in emission order with their scope.
    reasons: Vec<(Option<FileId>, String, ryo_relations::Missing)>,
}

impl<R> Rows<R> for LocalRows {
    fn write(&mut self, _: R) { self.writes += 1; }
    fn partial(&mut self, cause: ryo_relations::ReportText<'_>, missing: ryo_relations::Missing) {
        self.reasons.push((None, <&str>::from(cause).to_owned(), missing));
    }
    fn partial_at(&mut self, file: FileId, cause: ryo_relations::ReportText<'_>, missing: ryo_relations::Missing) {
        self.reasons.push((Some(file), <&str>::from(cause).to_owned(), missing));
    }
}

/// Clones record both ends of measured extents against the same point names.
#[derive(Clone, Default)]
struct PointLog(Arc<Mutex<Vec<PointEvent>>>);

/// Preserve each event so tests can check balanced extents and exact outcomes.
enum PointEvent {
    /// A caller entered this point.
    Enter(PointName),
    /// A caller left this point with its row counts.
    Leave(PointName, ryo_measure::RowsIn, ryo_measure::RowsOut),
    /// The operation reported this named outcome.
    Outcome(PointName, ryo_measure::OutcomeName),
}

impl Instruments for PointLog {
    type Start = PointName;
    fn enter(&self, point: PointName) -> PointName {
        self.0.lock().unwrap_or_else(std::sync::PoisonError::into_inner).push(PointEvent::Enter(point));
        point
    }
    fn leave(&self, point: PointName, input: ryo_measure::RowsIn, output: ryo_measure::RowsOut) {
        self.0.lock().unwrap_or_else(std::sync::PoisonError::into_inner).push(PointEvent::Leave(point, input, output));
    }
    fn outcome(&self, point: PointName, outcome: ryo_measure::OutcomeName) {
        self.0.lock().unwrap_or_else(std::sync::PoisonError::into_inner).push(PointEvent::Outcome(point, outcome));
    }
}

impl PointLog {
    fn counts(&self, name: &str) -> (usize, usize) {
        let events = self.0.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut counts = (0, 0);
        for event in events.iter() {
            match event {
                PointEvent::Enter(point) if <&str>::from(*point) == name => counts.0 += 1,
                PointEvent::Leave(point, _, _) if <&str>::from(*point) == name => counts.1 += 1,
                _ => {}
            }
        }
        counts
    }
}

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

/// Finding 2 and ledger L52: a whole-relation demand is written through `ryo_language::ColumnSet` (mirrors
/// `Wanted::Whole` @2a207464c:crates/ryo/crates/executor/src/reader_run/packet.rs:210).
fn whole(columns: &[ColumnNumber]) -> Demand {
    Demand::Columns(ryo_language::ColumnSet(columns.into()))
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
    visit: &mut impl FileVisit,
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
    assert!(std::ptr::eq(state.tree, tree));
    assert_eq!(state.source, bytes);
    state.model.clear();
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
) -> Result<Resolved, ProjectError> {
    let mut writer = LocalRows::default();
    let mut symbols = Symbols::default();
    let mut entries = ProjectEntries(Vec::new());
    let file = FileId::from(0);
    project.file_entries(request, file, bytes, &mut entries);
    assert!(entries.0.is_empty());
    let answer = project.file_rows(request, file, bytes, observed, &mut symbols, &mut writer);
    assert!(matches!(answer, Err(ProjectError::Unsupported)));
    assert_eq!(writer.writes, 0);
    assert!(writer.reasons.is_empty());
    answer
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
        ryo_relations::LanguageName::from("probe".to_owned()),
        LanguageBuild::from("0.0.0".to_owned()),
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
    fn entries(&self, paths: &[ryo_language::FilePath]) -> ObservedEntries {
        let observed = self.observed.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        ObservedEntries::new(paths.iter().map(|path| ryo_language::EntryObservation {
            path: path.clone(),
            state: observed.get(Path::new(path.as_ref())).copied().unwrap_or(ObservedEntryState::Unknown),
        }).collect())
    }
    fn search_scope(&self) -> &ProjectSearchScope {
        &self.scope
    }
}

/// A test's visit that fills one relation through the lent `FactSource` into a local sink.
struct FillOnVisit {
    /// Columns retained by this visit for borrowed readback.
    collect: LocalColumns,
    /// The file's own words, a layer over an empty base.
    words: Dictionary,
    /// What each fill answered.
    answers: Vec<String>,
}

impl FileVisit for FillOnVisit {
    fn visit<F: ryo_language::FactSource>(&mut self, file: FileFacts<'_, F>) {
        let answer = file.facts.fill(
            Relation::SyntaxError,
            &Demand::Exists,
            &mut self.words,
            &mut self.collect,
        );
        self.answers.push(match answer {
            FactAnswer::Answered(extent) => format!("{extent:?}"),
            FactAnswer::Partial(_) => String::from("partial"),
            FactAnswer::Refused(cause) => format!("{cause:?}"),
        });
    }
}

/// Collect one visit in this crate's local column sink.
fn fill_on_visit() -> FillOnVisit {
    FillOnVisit {
        collect: LocalColumns::default(),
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

/// Ledger L67 (proof, the call form the listing gives): the points test checks every point through measure's concept
/// path using its own point log (mirrors the point contract
/// @2a207464c:crates/ryo/crates/values/src/profile.rs:113).
fn every_point_reported(recording: &PointLog, walk: &dyn ryo_language::WalkEngine, fills: &[Relation], names: &[(Relation, &str)]) {
    let mut points = [
        "language.vocabulary",
        "language.open",
        "language.walk",
        "language.walk.syntax",
        "language.walk.tree",
        "language.walk.model",
        "language.walk.recognize",
        "language.consume",
        "language.token_words",
        "language.notes",
        "language.named",
        "language.project",
        "language.project_entries",
        "language.project.resolve",
        "language.project.file_rows",
        "language.project.file_entries",
        "language.project.context",
        "language.project.manifest",
        "language.project.spread",
        "language.open.layer",
        "language.walk.clear",
        "language.vocabulary.freeze",
        "language.walk.writer",
        "language.walk.finished",
    ].map(String::from).to_vec();
    points.extend(walk.projections().iter().map(|r| relation_point("projection", *r, names)));
    points.extend(fills.iter().map(|r| relation_point("fill", *r, names)));
    for point in points {
        let (entered, left) = recording.counts(&point);
        assert!(entered > 0);
        assert_eq!(entered, left);
    }
}

/// Construct the observable name from the catalog spelling used by the projection or fill.
fn relation_point(operation: &str, relation: Relation, names: &[(Relation, &str)]) -> String {
    let name = names.iter().find(|(key, _)| *key == relation).map(|(_, name)| name);
    assert!(name.is_some(), "fixture must name every exercised relation");
    format!("language.{operation}.{}", name.copied().unwrap_or_default())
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

/// Finding 17, project_context/service.rs:7-29. Keep input order when forwarding and sort only the lookup batch.
fn ordered_receipt(inventory: Arc<ryo_language::GivenProjectInventory>, context: &impl ryo_language::ProjectContext) {
    let owned: ryo_language::GivenProjectInventory = inventory.as_ref().clone();
    let batch = ObservedEntries::new(owned.entries);
    let receipt = context.receipt(&batch.clone());
    assert_eq!(receipt, context.entries(&batch));
    assert!(receipt.windows(2).all(|pair| pair[0].path <= pair[1].path));
}

/// M3.4 and M2.106. Hand borrowed source bytes to a walk and preserve the supplied authority on project input.
fn request_inputs<'a>(mut walk: WalkRequest<'a>, bytes: ByteSlice<'a>, request: &ryo_language::ProjectToRead<'_>) {
    walk.source = bytes;
    let _: &[u8] = walk.source.into();
    let _inventory = (request.repository, request.search_scope, request.given_inventory);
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
fn consulted(answer: &ryo_language::ProjectAnswer) -> &[ryo_language::ProjectDependency] {
    &answer.consulted
}

/// Facts/service.rs:114 checks the fixed vocabulary independently of the ordinary names in the base.
fn fixed(vocabulary: &ryo_language::WalkVocabulary, word: ryo_language::FixedWord) -> ryo_symbols::TextId {
    ConnectionService::default().fixed(&vocabulary.fixed, word)
}

/// Check_session.rs:1336-1350 validates the batch before accepting either result.
fn batched_file(
    file: ryo_language::NumberedFile<'_>, request: WalkRequest<'_>, project: &dyn FileProject,
    schemas: [&ryo_language::FileRelation; 2], symbols: &mut Symbols,
    sinks: &mut [&mut dyn TableFill; 2], ordinary: &mut dyn TableFill,
) -> Result<Vec<Result<ryo_language::FileRows, WalkError>>, &'static str> {
    file.facts.fill(Relation::SyntaxError, &Demand::Exists, file.fact_words, ordinary);
    let named = ryo_language::NamedRequest {
        tree: file.tree, relations: &schemas, request, project, words: file.named_words, symbols,
    };
    let answers = file.facts.named(named, sinks);
    if answers.len() != schemas.len() {
        return Err("provider returned the wrong number of named tables");
    }
    Ok(answers)
}

/// Constants appear in the provider's static configuration table (configuration.rs:60-76).
trait ConfigurationFixture {
    /// Const construction permits linking each parser setting into the registered identity.
    const ID: ryo_language::ParseConfigurationIdentity<'static> =
        ryo_language::ParseConfigurationIdentity::literal(b"configured");
}

/// Screen preparation preserves candidate order in a single lexical classification.
fn classified(test: &dyn ryo_language::IdentifierTest, candidates: &[ryo_language::NameText<'_>]) {
    let mut forms = vec![ryo_language::WordForm::NotIdentifier; candidates.len()];
    test.classify(candidates, &mut forms);
    assert!(forms.contains(&ryo_language::WordForm::Identifier));
}

/// Project resolution observes the requested paths once and keeps its original byte evidence.
fn observed(project: &dyn FileProject, paths: &[ryo_language::FilePath], resolved: Resolved) {
    let receipt = project.entries(paths);
    let context = ryo_language::ProjectContextService::default();
    use ryo_language::ProjectContext;
    assert!(context.entries(&receipt).iter().map(|entry| &entry.path).eq(paths));
    assert_eq!(receipt.as_slice(), context.entries(&receipt));
    let dependencies: Vec<ryo_language::ProjectDependency> = resolved.consulted;
    assert!(dependencies.iter().all(|dep| paths.contains(&dep.path)));
}

/// Local consumer calls the lent language provider on each requested node in order.
struct RenderVisit<'a> {
    /// Nodes reached by this file visit.
    nodes: &'a [ryo_table::Position],
    /// Context supplied to the provider with each node.
    context: &'a ryo_operators::RenderContext,
    /// Preserve the provider's replies in request order.
    replies: Vec<RenderOutcome>,
    /// Preserve the first walk refusal.
    result: Result<(), WalkError>,
}

impl ryo_language::NumberedConsumer for RenderVisit<'_> {
    fn consume<F: ryo_language::FactSource>(&mut self, file: ryo_language::NumberedFile<'_, F>, _: &mut Symbols) {
        self.result = self.nodes.iter().try_for_each(|&node| {
            let request = RenderRequest { node, context: self.context };
            self.replies.push(file.facts.render(request, file.fact_words)?);
            Ok(())
        });
    }
}

/// A linked entry opens its concrete provider once per worker (walk/numbered.rs:61-73).
trait ProbeEntry {
    /// Keep the typed reader and both dictionary layers across successive file requests.
    fn open(&self) -> Box<dyn ProbeWorker + '_>;
}

/// A worker dispatches once before a file is lent, leaving the render step monomorphized.
trait ProbeWorker {
    /// Run the given consumer inside this file's visit while the tree and provider state live.
    fn scan(&mut self, request: WalkRequest<'_>, project: &dyn FileProject,
            tree: &mut FileTree, symbols: &mut Symbols, consumer: &mut RenderVisit<'_>) -> Result<(), WalkError>;
}

impl<W: WalkUseCase, I: Instruments> ProbeEntry for NumberedWalk<W, I> {
    fn open(&self) -> Box<dyn ProbeWorker + '_> {
        Box::new(self.open_typed())
    }
}

impl<R: ryo_language::TypedReader> ProbeWorker for R {
    fn scan(&mut self, request: WalkRequest<'_>, project: &dyn FileProject,
            tree: &mut FileTree, symbols: &mut Symbols, consumer: &mut RenderVisit<'_>) -> Result<(), WalkError> {
        self.visit(request, RelationNeeds(&[]), &[], project, tree, symbols, consumer)
    }
}

/// Edge registration holds an erased whole-file entry whose worker knows the concrete provider.
struct ProbeRegistration;

impl ryo_language::LanguageRegistration for ProbeRegistration {
    type Registered = Box<dyn ProbeEntry>;

    fn register<W: WalkUseCase, I: Instruments, P: ryo_language::ProjectEngine + 'static>(
        &mut self, _: ryo_relations::LanguageName, _: LanguageBuild, walk: NumberedWalk<W, I>, _: P,
    ) -> Self::Registered {
        Box::new(walk)
    }
}

/// The linked entry runs two files on one worker, lending its concrete source to the local render consumer.
fn composed_file<W: WalkUseCase, I: Instruments, P: ryo_language::ProjectEngine + 'static>(
    walk: NumberedWalk<W, I>, project_engine: P, requests: [WalkRequest<'_>; 2], project: &dyn FileProject,
    tree: &mut FileTree, symbols: &mut Symbols, consumer: &mut RenderVisit<'_>,
) -> Result<(), WalkError> {
    use ryo_language::LanguageRegistration;
    let entry = ProbeRegistration.register(
        ryo_relations::LanguageName::from("fixture".to_owned()), LanguageBuild::from("fixture".to_owned()),
        walk, project_engine,
    );
    let mut worker = entry.open();
    for request in requests {
        worker.scan(request, project, tree, symbols, consumer)?;
        assert!(consumer.result.is_ok());
    }
    Ok(())
}

/// Numbered supplier, check_session.rs:1336. Two surviving schemas and fact fills share one worker across files.
fn interleaved_files(
    reader: &mut dyn ryo_language::NumberedReader, project: &dyn FileProject,
    schemas: [&ryo_language::FileRelation; 2], tree: &mut FileTree, symbols: &mut Symbols,
) -> Result<(), WalkError> {
    let mut first = LocalColumns::default();
    let mut second = LocalColumns::default();
    let mut ordinary = LocalColumns::default();
    for (id, path) in [(0, "first"), (1, "second")] {
        let request = || WalkRequest {
            path: path.into(), file: FileId::from(id), source: b"x".as_slice().into(),
            naming: LanguageNaming::Detected, notes: NoteRequest::Unwanted, fields: FieldRequest::Unwanted,
        };
        first.columns.clear();
        second.columns.clear();
        ordinary.columns.clear();
        reader.visit(request(), RelationNeeds(&[Relation::SyntaxError]), &schemas, project, tree, symbols,
            &mut |file, symbols| {
                let mut sinks: [&mut dyn TableFill; 2] = [&mut first, &mut second];
                let answers = batched_file(file, request(), project, schemas, symbols, &mut sinks,
                                           &mut ordinary);
                assert!(matches!(answers.as_deref(), Ok([Ok(ryo_language::FileRows::Complete),
                                                         Ok(ryo_language::FileRows::Partial(_))])));
            })?;
    }
    Ok(())
}

/// Preserve original project receipt bytes and lend the note buffer without reallocating its contents.
fn original_evidence(digest: [u8; 16], notes: Vec<u8>) {
    let fingerprint = ryo_language::DependencyFingerprint::from(u128::from_le_bytes(digest));
    assert_eq!(u128::from(fingerprint).to_le_bytes(), digest);
    let ptr = notes.as_ptr();
    let bytes = Bytes::from(notes);
    let view = <&[u8]>::from(bytes.as_slice());
    assert_eq!(view.as_ptr(), ptr);
    let returned = Vec::from(bytes);
    assert_eq!(returned.as_ptr(), ptr);
}

/// The linked adapter preserves the registry order when it hands back the connections.
fn linked_adapter_order(registry: ryo_language::Languages) {
    use ryo_language::LanguagePort;
    let names: Vec<_> = registry.0.iter().map(|link| link.name().clone()).collect();
    let port = ryo_language::outbound::language::factory::linked(registry, PointLog::default());
    let actual: Vec<_> = port.connections().iter().map(|link| link.name().clone()).collect();
    assert_eq!(actual, names);
}
