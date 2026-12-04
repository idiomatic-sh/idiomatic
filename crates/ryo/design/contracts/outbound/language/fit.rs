// Compile probes of outbound/language: its listed interface used the way the moved code and its callers use it.
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use ryo_language::contract::{Collect, ManifestDir, WalkAllocations};
use ryo_language::domain::connection::interface::Connection as _;
use ryo_language::inbound::use_cases::project::interface::ProjectUseCase;
use ryo_language::inbound::use_cases::walk::interface::WalkUseCase;
use ryo_language::{
    ByteSlice, Bytes, ConnectionService, Coverage, FactAnswer, FieldNames, FieldRequest, FileCompleteness, FileFacts,
    FileProject, FileRelation, FileRows, FileVisit, Fill, FillCompleteness, FillExtent, FillItem, Fillers,
    FixedNames, FixedNamesError, IdentifierTest, KeyedFillItem, LanguageBuild, LanguageConnection, LanguageNaming,
    LanguagePoint, LinkedProject, ManifestName, ManifestReader, NamedRequest, NoteRequest, NumberedWalk,
    ObservedEntries, ObservedEntryState, ParseConfigurationIdentity, PrimaryFileRole, ProjectEntries, ProjectError,
    ProjectRequest, ProjectSearchScope, ProjectUse, Recognition, RelationNeeds, Resolved, SkippedDirectory,
    SourcePath, SourceWords, Support, Symbols, SyntaxCompleteness, TextCarriage, WalkError, WalkKinds, WalkRequest,
    WalkVocabulary, WordForm,
};
use ryo_measure::{Instruments, InstrumentsOff, PointName, RecordingInstruments};
use ryo_operators::{Demand, RenderOutcomes, RenderRequests};
use ryo_relations::syntax_child::{SyntaxChild, SyntaxChildColumn, SyntaxChildRow};
use ryo_relations::{AbsenceCause, Column, FileId, NodeId, Relation, Rows};
use ryo_symbols::Dictionary;
use ryo_table::{CellWord, ColumnNumber, Count, NameText, TableFill};
use ryo_tree::{FileTree, FileTreeWriter, KindBits};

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

/// A language's walk holding the kit it was linked with and shared parser state (decision 16: the walk passes the kit
/// it holds to `Connection::file_source`).
struct ProbeWalk<I: Instruments> {
    /// The adapter `link!` handed the walk.
    instruments: I,
    /// Parser settings shared by every clone of the walk.
    settings: Arc<HashMap<&'static str, u32>>,
}

/// The fixture language's identifier test, a value trait (mirrors `fn is_identifier(text: &str) -> bool`
/// @2a207464c:crates/ryo/languages/python/src/inbound/contracts/parse/contract.rs:40).
struct Keywords {
    /// The words that are never identifiers.
    reserved: &'static [&'static str],
}

impl IdentifierTest for Keywords {
    fn classify(&self, text: NameText<'_>) -> WordForm {
        if self.reserved.contains(&text.0) { WordForm::NotIdentifier } else { WordForm::Identifier }
    }
}

/// The one identifier test the fixture language declares.
static KEYWORDS: Keywords = Keywords { reserved: &["def", "class"] };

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
    ryo_operators::RenderOutcome::Unsupported(ryo_language::RenderReason(reason.0))
}

impl<I: Instruments> Fillers for ProbeWalk<I> {
    type File<'f> = ProbeFile<'f>;
    fn syntax_child(file: &mut Self::File<'_>, _words: &mut Dictionary, _demand: &Demand, rows: &mut impl Rows<SyntaxChildRow>) -> Fill {
        file.model.clear();
        file.model.extend(file.tree.kind_codes().iter().map(|kind| u32::from(kind.0)));
        for (at, _) in file.model.iter().enumerate() {
            let child = u64::try_from(at).unwrap_or(u64::MAX);
            rows.write(SyntaxChildRow { parent: NodeId(0), child: NodeId(child) });
        }
        Fill::Written(FillExtent::Asked)
    }
    fn completeness(_file: &Self::File<'_>) -> FileCompleteness {
        FileCompleteness { syntax: SyntaxCompleteness::Complete, lexical: SyntaxCompleteness::Complete }
    }
    fn coverage(relation: Relation) -> Coverage {
        if relation == Relation::Package { Coverage::Elsewhere } else { Coverage::Answers }
    }
    fn fills_are_complete(_file: &mut Self::File<'_>) -> FillCompleteness {
        FillCompleteness::Complete
    }
    fn named(_file: &mut Self::File<'_>, _request: NamedRequest<'_, '_>, _out: &mut dyn TableFill) -> Result<FileRows, WalkError> {
        Ok(FileRows::Complete)
    }
    fn notes(file: &mut Self::File<'_>, _tree: &FileTree, bytes: ByteSlice<'_>, out: &mut Bytes) {
        out.0.extend_from_slice(&bytes.0[..bytes.0.len().min(file.source.len())]);
    }
    fn render(_file: &mut Self::File<'_>, requests: RenderRequests<'_>, _words: &mut Dictionary) -> Result<RenderOutcomes, WalkError> {
        Ok(RenderOutcomes(requests.0.iter().map(|_| unprovable(ryo_relations::UnknownReason(3))).collect()))
    }
    fn spells(_kind: KindBits) -> TextCarriage {
        TextCarriage::CarriesText
    }
    fn vocabulary() -> WalkVocabulary {
        WalkVocabulary { kinds: WalkKinds(Vec::new()), fields: FieldNames(Vec::new()), fixed: FixedNames(Vec::new()) }
    }
}

/// Finding 1 of the earlier review and decision 16: a walk writes the caller's tree, makes the `FactSource` over its
/// per-file state with the kit it holds and lends both in one `FileFacts` (mirrors `let mut source =
/// fillers::file_source::<TomlWalk<WalkPorts>>(&mut file); visit.visit(FileFacts { table, .. facts: &mut source });`
/// @2a207464c:crates/ryo/languages/toml/src/inbound/contracts/walk/contract.rs:68).
impl<I: Instruments> WalkUseCase for ProbeWalk<I> {
    type Scratch = Vec<u32>;
    const KIND_COUNT: Count = Count(4);
    fn capabilities(&self) -> &'static [ryo_relations::OptionalCapability] {
        &[]
    }
    fn configuration_identity(&self) -> ParseConfigurationIdentity<'_> {
        ParseConfigurationIdentity("")
    }
    fn includes_expansions(&self, _relation: Relation) -> ryo_relations::Expansions {
        ryo_relations::Expansions::Included
    }
    fn named_declarations(&self) -> &'static [FileRelation] {
        &[]
    }
    fn recognizes(&self, path: SourcePath<'_>, naming: LanguageNaming) -> Recognition {
        if naming == LanguageNaming::Named || path.0.ends_with(".walk") { Recognition::Reads } else { Recognition::Declines }
    }
    fn skips(&self) -> &'static [SkippedDirectory] {
        &[]
    }
    fn source_words(&self) -> SourceWords {
        SourceWords::Declared { identifier: &KEYWORDS, columns: &[] }
    }
    fn unknown_reasons(&self) -> &'static [ryo_relations::UnknownName] {
        &[]
    }
    fn uses_project(&self) -> ProjectUse {
        ProjectUse::Ignores
    }
    fn walk(&self, request: WalkRequest<'_>, _needs: RelationNeeds<'_>, tree: &mut FileTreeWriter<'_>, scratch: &mut Self::Scratch, visit: &mut dyn FileVisit) -> Result<(), WalkError> {
        if self.settings.is_empty() && request.source.0.is_empty() {
            return Err(WalkError::Library);
        }
        let finished = tree.finished();
        let mut file = ProbeFile { tree: finished, source: request.source.0, model: scratch };
        let mut source = ConnectionService::default().file_source::<Self, I>(&mut file, &self.instruments);
        visit.visit(FileFacts { tree: finished, source: request.source, file: request.file, path: request.path, facts: &mut source });
        Ok(())
    }
}

/// A fill item the `fills!` expansion writes for the fixture language, with one key body.
struct ChildFill;

impl FillItem for ChildFill {
    type Relation = SyntaxChild;
    type Walk = ProbeWalk<InstrumentsOff>;
    fn fill(file: &mut ProbeFile<'_>, words: &mut Dictionary, rows: &mut impl Rows<SyntaxChildRow>) {
        let _ = <ProbeWalk<InstrumentsOff> as Fillers>::syntax_child(file, words, &Demand::Exists, rows);
    }
}

impl KeyedFillItem for ChildFill {
    const KEYS: &'static [Column] = &[Column::SyntaxChild(SyntaxChildColumn::Parent)];
    fn fill_key(file: &mut ProbeFile<'_>, _words: &mut Dictionary, _column: Column, key: CellWord, rows: &mut impl Rows<SyntaxChildRow>) {
        for (at, _) in file.model.iter().enumerate() {
            rows.write(SyntaxChildRow { parent: NodeId(key.0), child: NodeId(u64::try_from(at).unwrap_or(u64::MAX)) });
        }
    }
}

/// Finding 8: `filled_keyed` runs a key body only for a column the item has a body for, its own `KEYS`, as build 139
/// (mirrors `Wanted::Key(column, key) if I::KEYS.contains(&column) => {`
/// @2a207464c:crates/ryo/crates/language/src/domain/fillers/service.rs:93).
fn has_key_body<K: KeyedFillItem>(column: Column) -> bool {
    K::KEYS.contains(&column)
}

/// The fixture language's project read: no manifests, a role table shared across workers.
struct ProbeProject {
    /// The role of each path the language has classed, shared by every worker.
    roles: Arc<Mutex<HashMap<PathBuf, PrimaryFileRole>>>,
}

impl ProjectUseCase for ProbeProject {
    type Derived = ();
    fn package(&self) -> Support<ManifestReader<ryo_relations::package::Package, Self::Derived>> {
        ryo_language::absent(AbsenceCause::NoSuchConstruct)
    }
    fn file_entries(&self, _request: &ProjectRequest, _file: FileId, _bytes: &Bytes, _out: &mut ProjectEntries) {}
    fn file_rows(&self, _request: &ProjectRequest, _file: FileId, _bytes: &Bytes, _observed: &ObservedEntries, _symbols: &mut Symbols, _rows: &mut dyn ryo_relations::RowWriter) -> Result<Resolved, ProjectError> {
        Err(ProjectError::Unsupported)
    }
    fn manifests(&self) -> &'static [ManifestName] {
        &[]
    }
    fn primary_role(&self, path: SourcePath<'_>) -> PrimaryFileRole {
        let roles = self.roles.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        roles.get(Path::new(path.0)).copied().unwrap_or(PrimaryFileRole::Source)
    }
    fn project_entries(&self, _request: &ProjectRequest, _out: &mut ProjectEntries) {}
    fn resolve(&self, _request: &ProjectRequest) -> Result<Resolved<Self::Derived>, ProjectError> {
        Err(ProjectError::Unsupported)
    }
}

/// Ledger L53 (consumer form) and decision 13: a language's `linked` takes the kit, propagates the fixed-name refusal
/// with `?` and builds the connection as `link!` expands (mirrors `$crate::languages::link($name, ...)`
/// @2a207464c:crates/ryo/crates/sdk/src/resources/languages/macros/link.rs:30).
fn linked<I: Instruments>(instruments: I) -> Result<LanguageConnection, FixedNamesError> {
    let walk = ProbeWalk { instruments: instruments.clone(), settings: Arc::new(HashMap::new()) };
    let walk = NumberedWalk::new(walk, instruments.clone())?;
    let project = LinkedProject::new(ProbeProject { roles: Arc::new(Mutex::new(HashMap::new())) }, instruments);
    Ok(LanguageConnection::new(ryo_relations::LanguageName("probe".into()), LanguageBuild("0.0.0".into()), walk, project))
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
        let answer = file.facts.fill(Relation::SyntaxChild, &Demand::Exists, &mut self.words, self.collect.fill(Relation::SyntaxChild));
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
    FillOnVisit { collect: Collect::new(ryo_language::CountingStore::default()), words: empty_words(), answers: Vec::new() }
}

/// application/execute's per-file crossing: one reader per worker, one visit per file, and the lent file's facts filled
/// with its own words while both are borrowed from one `NumberedFile` (mirrors `reader.visit(request, &requested,
/// &demand.named, source.environment.as_deref().map(|e| e as &dyn l::FileProject), ..)`
/// @2a207464c:crates/ryo/crates/executor/src/check_session.rs:1621).
fn execute_visit(connection: &LanguageConnection, project: &LintProject, tree: &mut FileTree, out: &mut dyn TableFill) -> Result<Vec<String>, WalkError> {
    let mut reader = connection.walk().open();
    let mut symbols = Symbols::default();
    let mut answers = Vec::new();
    let request = WalkRequest {
        path: SourcePath("a.walk"),
        file: FileId(0),
        source: ByteSlice(b"one two"),
        naming: LanguageNaming::Detected,
        notes: NoteRequest::Unwanted,
        fields: FieldRequest::Unwanted,
    };
    let demand = whole(&[ColumnNumber(0), ColumnNumber(1)]);
    reader.visit(request, RelationNeeds(&[Relation::SyntaxChild]), &[], project, tree, &mut symbols, &mut |file, _symbols| {
        let answer = file.facts.fill(Relation::SyntaxChild, &demand, file.fact_words, &mut *out);
        answers.push(format!("{}", matches!(answer, FactAnswer::Answered(FillExtent::Asked))));
    })?;
    Ok(answers)
}

/// Finding 3 and ledger L59: a test's recording adapter reaches the projection point through the kit's projecting
/// entry (mirrors `routes_frozen(linked, manifest_dir, language)` @2a207464c:crates/ryo/crates/sdk/src/resources/languages/contract.rs:120).
fn projection_is_entered(connection: &LanguageConnection) -> bool {
    let recording = RecordingInstruments::new();
    ryo_language::contract::routes_frozen(connection, ManifestDir("tests/fixtures"), connection.name(), &recording);
    recording.enters(PointName::from(LanguagePoint::Projection(Relation::SyntaxChild))).0 > 0
}

/// Finding 5 and ledger L59: the integration targets link the crate's fixture language through its public fixture
/// factory and count its walk's allocations (mirrors `ryo::languages::contract::allocations_of_linked(&linked, ..)`
/// @f4ae3bd802:crates/ryo/languages/python/tests/allocation.rs:9).
fn fixture_allocations() -> Result<WalkAllocations, FixedNamesError> {
    let connection = ryo_language::inbound::use_cases::walk::fixtures::linked(InstrumentsOff::new())?;
    Ok(ryo_language::contract::allocations_of_linked(&connection, ManifestDir("tests/fixtures")))
}

/// Ledger L67 (proof, the call form the listing gives): the points test checks every point through measure's concept
/// path and this crate's re-export (mirrors the tool contract's `reports_every_point`
/// @2a207464c:crates/ryo/crates/values/src/profile.rs:113).
fn every_point_reported(recording: &RecordingInstruments) {
    ryo_measure::instruments::fixtures::tool_contract::reports_every_point(&recording.events(), &[PointName::from(LanguagePoint::Walk)]);
    ryo_language::reports_every_point(&recording.events(), &[PointName::from(LanguagePoint::Walk)]);
}

/// Ledger L12 (proof): the no-span sentinel sits beside `ByteSpan` (mirrors `pub const NO_SPAN: Span`
/// @2a207464c:crates/ryo/crates/relations/src/domain/relations/constants.rs:181).
const S: ryo_table::ByteSpan = ryo_table::NO_SPAN;

/// Ledger L74 (proof): the moved symbol table reads the cross-file name's place (mirrors `CROSS_PLACE`
/// @2a207464c:crates/ryo/crates/language/src/domain/symbols/service.rs:94).
fn cross() -> u32 {
    let _ = (ryo_relations::CROSS_FILE, ryo_relations::CROSS_PLACE.0);
    ryo_relations::CROSS_PLACE.0
}

/// A callback for the catalog's family macro (ledger L19).
macro_rules! count_relations {
    ($($relation:tt)*) => {};
}

// Ledger L19 (proof): `each_relation!` is reached by path from another crate (mirrors `macro_rules! each_relation`
// @2a207464c:crates/ryo/crates/relations/src/domain/catalog/service.rs:103).
ryo_relations::each_relation!(count_relations);
count_relations!(syntax_child syntax_error);

/// Ledger L11 (languages' request R-LANGS-1): a language's table laws compare `presence_of(..)` with `Presence::Present`
/// through `ryo_language` alone (mirrors python's table laws, 2a207464c:crates/ryo/languages/python/src/fixtures/table_laws.rs:144).
fn present(answer: ryo_language::Presence) -> bool {
    answer == ryo_language::Presence::Present
}
