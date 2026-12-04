// Compile probes of the nine language crates: each crate (named `lang` here) and the language contract it reaches
// through `ryo_language` alone, used the way the moved code uses them.
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use ryo_language::contract::{ExpectedPoint, ExpectedSpan, ExpectedStretch, ManifestDir, WalkAllocations};
use ryo_language::domain::connection::interface::Connection as _;
use ryo_language::inbound::use_cases::project::interface::ProjectUseCase;
use ryo_language::inbound::use_cases::walk::interface::WalkUseCase;
use ryo_language::{
    AbsenceCause, ByteSlice, Bytes, CellKind, ColumnNumber, ColumnSet, ConnectionService, Count, Coverage, Demand,
    Dictionary, FieldNames, FileColumn, FileCompleteness, FileFacts, FileId, FileRelation, FileRows, FileTree,
    FileTreeWriter, FileVisit, Fill, FillCompleteness, FillExtent, Fillers, FixedNames, FixedNamesError, FixedWord,
    FrozenDictionary, Instruments, InstrumentsOff, Intern, KindBits, LanguageBuild, LanguageConnection, LanguageName,
    LanguageNaming, Line, LineColumn, LinkedProject, Lookup, ManifestName, ManifestReader, NameRef,
    NameText, NamedRequest, NodeId, NumberedWalk, ObservedEntries, Package, ParseConfigurationIdentity,
    PrimaryFileRole, ProjectEntries, ProjectError, ProjectRequest, ProjectUse, Recognition, RelationNeeds,
    RenderOutcome, RenderRequest, RenderReason, Resolved, Rows, RowsIn, RowsOut, SkippedDirectory,
    SourcePath, SourceWords, Support, Symbols, SyntaxChildRow, SyntaxCompleteness, TableFill, TextBytes, TextCarriage,
    TextId, TreeRead, UnknownReason, WalkError, WalkKinds, WalkRequest, WalkVocabulary,
};

/// The reason python answers for a node whose rendered text it cannot prove (mirrors `pub(crate) const UNRENDERED:
/// ryo::languages::UnknownReason = ryo::languages::UnknownReason(24);`
/// @2a207464c:crates/ryo/languages/python/src/domain/rendering/constants.rs:7).
const UNRENDERED: UnknownReason = UnknownReason::from_le_bytes([24]);

/// The seven columns python's `indent-region` declares, in the catalog item's order (ledger L4, owner D2; mirrors
/// `id Id: NodeId => Node;` @2a207464c:crates/ryo/crates/relations/src/domain/relations/collections/relations/indent_region/item.rs:31).
const INDENT_REGION_COLUMNS: &[FileColumn] = &[
    FileColumn { name: NameRef::literal(b"id"), kind: CellKind::Node },
    FileColumn { name: NameRef::literal(b"parent"), kind: CellKind::Node },
    FileColumn { name: NameRef::literal(b"indentation"), kind: CellKind::Symbol },
    FileColumn { name: NameRef::literal(b"start_byte"), kind: CellKind::Number },
    FileColumn { name: NameRef::literal(b"end_byte"), kind: CellKind::Number },
    FileColumn { name: NameRef::literal(b"file"), kind: CellKind::File },
    FileColumn { name: NameRef::literal(b"span"), kind: CellKind::Span },
];

/// Ledger L4 and finding 2 (`NameRef` through `ryo_language`): python's `indent-region` is a named relation of the
/// language, declared as a constant the walk answers from `named_declarations` (mirrors `indent_region: IndentRegion =>
/// crate::domain::relations::collections::relations::indent_region::item::IndentRegionItem;`
/// @2a207464c:crates/ryo/languages/python/src/inbound/contracts/walk/fillers.rs:181).
const INDENT_REGION: FileRelation = FileRelation { name: NameRef::literal(b"indent-region"), columns: INDENT_REGION_COLUMNS };

/// The named schema used to type-check the column writer; the service test compares actual cells.
const NAMED: &[FileRelation] = &[INDENT_REGION];

/// The role python's renderer matches, read once per request from the operators' context text (mirrors `pub enum
/// RenderContext {` @2a207464c:crates/ryo/crates/language/src/domain/semantics/types.rs:58).
#[derive(Clone, Copy, PartialEq, Eq)]
enum RenderRole {
    /// A target on the left of an assignment.
    AssignmentTarget,
    /// The receiver before an attribute access.
    AttributeReceiver,
    /// An argument in a call's positional argument list.
    PositionalArgument,
}

/// A language's per-file view: the finished tree, the file's bytes and the buffers its fills reuse across files,
/// borrowed from the walk's scratch (mirrors `pub(crate) table: &'f NodeTable,`
/// @2a207464c:crates/ryo/languages/python/src/domain/node/types.rs:51).
struct ProbeFile<'f> {
    /// The tree the walk wrote and finished.
    tree: &'f FileTree,
    /// The file's bytes.
    source: &'f [u8],
    /// The buffers a fill builds on first need, kept in the walk's scratch.
    model: &'f mut Vec<u32>,
}

/// A language's walk: its parser behind a port, built in `linked`, and a clone of the kit it was linked with (mirrors
/// `walk: Arc::new(GoWalk { ports: WalkPorts { syntax: Arc::new(tree_sitter_go()) } }),`
/// @2a207464c:crates/ryo/languages/go/src/lib.rs:40).
struct ProbeWalk<I: Instruments> {
    /// The kit `linked` handed on; the walk enters its points through it.
    instruments: I,
    /// The parser's settings, shared by every worker.
    syntax: Arc<HashMap<&'static str, u32>>,
}

impl<I: Instruments> Fillers for ProbeWalk<I> {
    type File<'f> = ProbeFile<'f>;
    fn syntax_child(file: &mut Self::File<'_>, _words: &mut Dictionary, _demand: &Demand, rows: &mut impl Rows<SyntaxChildRow>) -> Fill {
        file.model.clear();
        file.model.extend(file.tree.kind_codes().iter().map(|kind| u32::from(u16::from(*kind))));
        for (at, _) in file.model.iter().enumerate() {
            rows.write(SyntaxChildRow { parent: NodeId::from(0), child: NodeId::from(u64::try_from(at).unwrap_or(u64::MAX)) });
        }
        Fill::Written(FillExtent::Asked)
    }
    fn completeness(_file: &Self::File<'_>) -> FileCompleteness {
        FileCompleteness { syntax: SyntaxCompleteness::Complete, lexical: SyntaxCompleteness::Complete }
    }
    fn coverage(_relation: ryo_language::Relation) -> Coverage {
        Coverage::Answers
    }
    fn fills_are_complete(_file: &mut Self::File<'_>) -> FillCompleteness {
        FillCompleteness::Complete
    }
    /// Ledger L4 (owner D2): the language's named fill writes one `take`/`column` pair per declared column, in order,
    /// as a type probe of batching, with synthetic cells; the service tests verify actual rows. It refuses
    /// a name it does not declare (mirrors `request.relations.iter().map(|_|
    /// Err(ParseError::Unsupported)).collect()` @2a207464c:crates/ryo/crates/language/src/domain/fillers/types.rs:190).
    fn named(file: &mut Self::File<'_>, request: NamedRequest<'_, '_>, out: &mut dyn TableFill) -> Result<FileRows, WalkError> {
        if request.relation.name != INDENT_REGION.name {
            return Err(WalkError::Unsupported);
        }
        for _column in request.relation.columns {
            let mut cells = out.take();
            cells.clear();
            cells.extend(file.model.iter().map(|each| ryo_language::CellWord::from(u64::from(*each))));
            out.column(cells);
        }
        Ok(FileRows::Complete)
    }
    fn notes(file: &mut Self::File<'_>, _tree: &FileTree, bytes: ByteSlice<'_>, out: &mut Bytes) {
        let input: &[u8] = bytes.into();
        out.0.extend_from_slice(&input[..input.len().min(file.source.len())]);
    }
    /// Finding 6 and ledger L81: python renders one request: each request's context text read once into the renderer's
    /// role, the rendered text interned into the file's own words, and an unprovable text answering the reason by its
    /// number (mirrors `None => RenderOutcome::Unsupported(UNRENDERED),`
    /// @2a207464c:crates/ryo/languages/python/src/inbound/contracts/walk/fillers.rs:246).
    fn render(file: &mut Self::File<'_>, request: RenderRequest<'_>, words: &mut Dictionary) -> Result<RenderOutcome, WalkError> {
        let role = match request.context.0.as_ref() {
            "assignment-target" => RenderRole::AssignmentTarget,
            "attribute-receiver" => RenderRole::AttributeReceiver,
            "positional-argument" => RenderRole::PositionalArgument,
            _ => {
                return Ok(RenderOutcome::Unsupported(RenderReason::from(u8::from(UNRENDERED))));
            }
        };
        let place = usize::try_from(u32::from(request.node)).unwrap_or(usize::MAX);
        let outcome = match file.source.get(place..) {
            Some(_) if role == RenderRole::AssignmentTarget && file.model.is_empty() => RenderOutcome::NotApplicable,
            Some(text) => RenderOutcome::Rendered(words.intern(TextBytes::from(text))),
            None => RenderOutcome::Unsupported(RenderReason::from(u8::from(UNRENDERED))),
        };
        Ok(outcome)
    }
    fn spells(_kind: KindBits) -> TextCarriage {
        TextCarriage::Carries
    }
    fn vocabulary() -> WalkVocabulary {
        WalkVocabulary { kinds: WalkKinds(Vec::new()), fields: FieldNames(Vec::new()), fixed: FixedNames(Vec::new()) }
    }
}

/// Note 2 and finding 2 (`RowsIn`/`RowsOut` through `ryo_language`): the walk enters `language.walk.syntax` around the
/// parse and `language.walk.finished` around the writer's finish, and lends its file through the kit it holds
/// (mirrors `let mut source = fillers::file_source::<TomlWalk<WalkPorts>>(&mut file);`
/// @2a207464c:crates/ryo/languages/toml/src/inbound/contracts/walk/contract.rs:64).
impl<I: Instruments> WalkUseCase for ProbeWalk<I> {
    type Scratch = Vec<u32>;
    const KIND_COUNT: Count = Count::from_le_bytes(4usize.to_le_bytes());
    fn capabilities(&self) -> &'static [ryo_language::OptionalCapability] {
        &[]
    }
    fn configuration_identity(&self) -> ParseConfigurationIdentity<'_> {
        ParseConfigurationIdentity::from("")
    }
    fn includes_expansions(&self, _relation: ryo_language::Relation) -> ryo_language::Expansions {
        ryo_language::Expansions::Included
    }
    fn named_declarations(&self) -> &'static [FileRelation] {
        NAMED
    }
    fn recognizes(&self, path: SourcePath<'_>, naming: LanguageNaming) -> Recognition {
        if naming == LanguageNaming::Named || <&str>::from(path).ends_with(".py") { Recognition::Reads } else { Recognition::Declines }
    }
    fn skips(&self) -> &'static [SkippedDirectory] {
        &[]
    }
    fn source_words(&self) -> SourceWords {
        SourceWords::Undeclared
    }
    fn unknown_reasons(&self) -> &'static [ryo_language::UnknownName] {
        &[]
    }
    fn uses_project(&self) -> ProjectUse {
        ProjectUse::Reads
    }
    fn walk(&self, request: WalkRequest<'_>, _needs: RelationNeeds<'_>, tree: &mut FileTreeWriter<'_>, scratch: &mut Self::Scratch, visit: &mut dyn FileVisit) -> Result<(), WalkError> {
        let parse = self.instruments.enter("python.walk.syntax".into());
        let written = self.syntax.len();
        self.instruments.leave(parse, RowsIn::from(0), RowsOut::from(u64::try_from(written).unwrap_or(u64::MAX)));
        let finishing = self.instruments.enter("python.walk.finished".into());
        tree.classify_written_fields(|written, at| written.field_of(at));
        let finished = tree.finished();
        self.instruments.leave(finishing, RowsIn::from(0), RowsOut::from(0));
        let bytes: &[u8] = request.source.into();
        let mut file = ProbeFile { tree: finished, source: bytes, model: scratch };
        let mut source = ConnectionService::default().file_source::<Self, I>(&mut file, &self.instruments);
        visit.visit(FileFacts { tree: finished, source: bytes.into(), file: request.file, path: request.path, facts: &mut source });
        Ok(())
    }
}

/// A language's project reader holding its manifest roles, shared by every worker.
struct ProbeProject {
    /// The role of each manifest the language has classed.
    roles: Arc<Mutex<HashMap<&'static str, PrimaryFileRole>>>,
}

impl ProjectUseCase for ProbeProject {
    type Derived = ();
    fn package(&self) -> Support<ManifestReader<Package, Self::Derived>> {
        ryo_language::absent(AbsenceCause::NoSuchConstruct)
    }
    fn file_entries(&self, _request: &ProjectRequest, _file: FileId, _bytes: &Bytes, _out: &mut ProjectEntries) {}
    fn file_rows(&self, _request: &ProjectRequest, _file: FileId, _bytes: &Bytes, _observed: &ObservedEntries, _symbols: &mut Symbols, _rows: &mut impl ryo_language::RowWriter) -> Result<Resolved, ProjectError> {
        Err(ProjectError::Unsupported)
    }
    fn manifests(&self) -> &'static [ManifestName] {
        &[]
    }
    fn primary_role(&self, path: SourcePath<'_>) -> PrimaryFileRole {
        let roles = self.roles.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        roles.get(<&str>::from(path)).copied().unwrap_or(PrimaryFileRole::Source)
    }
    fn project_entries(&self, _request: &ProjectRequest, _out: &mut ProjectEntries) {}
    fn resolve(&self, _request: &ProjectRequest) -> Result<Resolved<Self::Derived>, ProjectError> {
        Err(ProjectError::Unsupported)
    }
}

/// Finding 1 and ledger L1, L53 (consumer form): a language links with any kit and writes no `'static` of its own: the
/// trait carries it, so the walk holding a clone goes into the connection; the fixed-name refusal propagates with `?`
/// (mirrors `ryo::link!(` @2a207464c:crates/ryo/languages/python/src/lib.rs:56).
fn linked_here<I: Instruments>(instruments: I) -> Result<LanguageConnection, FixedNamesError> {
    let walk = ProbeWalk { instruments: instruments.clone(), syntax: Arc::new(HashMap::new()) };
    let walk = NumberedWalk::new(walk, instruments.clone())?;
    let project = LinkedProject::new(ProbeProject { roles: Arc::new(Mutex::new(HashMap::new())) }, instruments);
    Ok(LanguageConnection::new(LanguageName("python".into()), LanguageBuild("0.0.0".into()), walk, project))
}

/// Finding 1 and ledger L1: the crate's own `linked` takes a generic kit with no bound of the caller's (mirrors
/// `pub fn linked() -> ryo::languages::Language {` @2a207464c:crates/ryo/languages/html/src/lib.rs:18).
fn link_any<I: Instruments>(instruments: I) -> Result<LanguageConnection, FixedNamesError> {
    lang::linked(instruments)
}

/// Finding 11 and ledger L53: an edge or benchmark builds its language list from the kit it passes and handles the
/// fixed-name refusal (mirrors `let languages = ryo::linter::Languages(vec![ryo_rust::linked()]);`
/// @2a207464c:crates/ryo/languages/rust/benchmarks/linters/clippy/composition/commands.rs:66).
fn languages_for_bench() -> Result<ryo_language::Languages, FixedNamesError> {
    Ok(ryo_language::Languages(vec![lang::linked(InstrumentsOff::new())?]))
}

/// Ledger L53 (proof): the fixed-name refusal prints (mirrors `#[error("the fixed name at place {} is stated before, at
/// place {}", .again.0, .first.0)]` @2a207464c:crates/ryo/crates/language/src/domain/fixed_names/errors.rs:26).
fn e(x: &FixedNamesError) -> String {
    x.to_string()
}

/// Finding 3 (a) and ledger L59: a language's allocation test counts its linked walk through the kit and compares each
/// sample with its own full discard traversal using the kit’s paired counters (mirrors `ryo::languages::contract::allocations_of_linked(`
/// @f4ae3bd802:crates/ryo/languages/go/tests/allocation.rs:9).
fn walk_allocates_no_more(mut library: impl FnMut(&ryo_language::SourceFile) -> Result<(), WalkError>) -> Result<bool, FixedNamesError> {
    let kit = InstrumentsOff::new();
    let linked = lang::linked(kit)?;
    let dir = ManifestDir::from(env!("CARGO_MANIFEST_DIR"));
    let mut collector = ryo_language::contract::Collect::new(ryo_language::CountingStore::new());
    let counted: WalkAllocations = ryo_language::contract::allocations_of_linked(&linked, dir, &mut library, &mut collector);
    Ok(counted.0.iter().all(|each| each.walked <= each.parser))
}

/// Finding 3 (c), finding 4 and ledger L59: `walk_contract_cases` runs the kit's walk cases on the crate's fixture walk
/// (mirrors `pub fn walk() -> impl ryo::languages::Walk {` @2a207464c:crates/ryo/languages/python/src/lib.rs:81).
fn walk_contract_cases() {
    ryo_language::contract::walk(&lang::fixtures::walk(InstrumentsOff::new()));
}

/// The conformance and frozen-routes tests pass the kit to the kit's projecting entries (outbound/language decision
/// 20; mirrors `ryo::languages::contract::conformance(` @2a207464c:crates/ryo/languages/go/tests/conformance.rs:4).
fn conformance_and_routes() -> Result<(), FixedNamesError> {
    let linked = lang::linked(InstrumentsOff::new())?;
    let mut collect = ryo_language::contract::Collect::new(ryo_language::CountingStore::new());
    ryo_language::contract::conformance(&linked, ManifestDir::from(env!("CARGO_MANIFEST_DIR")), &lang::fixtures::expected(), &InstrumentsOff::new(), &mut collect);
    ryo_language::contract::routes_frozen(&linked, ManifestDir::from(env!("CARGO_MANIFEST_DIR")), linked.name(), &InstrumentsOff::new(), &mut collect);
    Ok(())
}

/// Finding 2 and ledger L52 (proof): a language makes a file's words with no loaded programs through `ryo_language`
/// alone (mirrors `Ok(facts::file_words(&facts::base_words(`
/// @2a207464c:crates/ryo/languages/python/src/fixtures/walking.rs:356).
fn d() -> FrozenDictionary {
    FrozenDictionary::default()
}

/// Finding 7 and ledger L52: python's `walk_words` interns the checked fixed names before freezing the base of the file
/// layer, and a fixed name is read back through `Connection::fixed` (mirrors `facts::fixed(words, handle)`
/// @2a207464c:crates/ryo/languages/python/src/domain/model/names/service.rs:218).
fn walk_words(fixed: &[NameText<'static>]) -> Result<Dictionary, FixedNamesError> {
    let _checked = ryo_language::CheckedNames::try_from(fixed)?;
    let mut base = d().layer();
    base.intern(TextBytes::from(&b""[..]));
    for name in fixed {
        base.intern(TextBytes::from(<&str>::from(*name).as_bytes()));
    }
    let mut words = base.freeze().layer();
    for _ in 0..2 {
        words.clear();
        for (place, name) in fixed.iter().enumerate() {
            let handle = FixedWord::from(u32::try_from(place).unwrap_or(u32::MAX));
            let id = ConnectionService::default().fixed(&words, handle);
            let spelling = TextBytes::from(<&str>::from(*name).as_bytes());
            assert_eq!(words.text(id), spelling);
            assert_eq!(words.intern(spelling), id);
        }
    }
    Ok(words)
}

/// Finding 2 (`ColumnSet` through `ryo_language`): python's `walked_rows` asks every catalog column of a relation
/// (mirrors `Wanted::Whole` @2a207464c:crates/ryo/crates/executor/src/reader_run/packet.rs:210).
fn whole(columns: &[ColumnNumber]) -> Demand {
    Demand::Columns(ColumnSet(columns.into()))
}

/// Finding 2 (`Line`/`LineColumn` through `ryo_language`): an `expected.rs` span is written with named points
/// (mirrors `span: span((1, 1), (1, 53)),` @2a207464c:crates/ryo/languages/go/tests/fixtures/relations/comment/expected.rs:13).
fn expected_span() -> ExpectedStretch {
    ryo_language::contract::span(ExpectedSpan {
        from: ExpectedPoint { line: Line::from(1), column: LineColumn::from(1) },
        to: ExpectedPoint { line: Line::from(1), column: LineColumn::from(53) },
    })
}

/// Ledger L17 (proof): a caller can read the borrowed spelling of an out-of-range id without a
/// guard (mirrors `Some(languages::facts::text(self.words, languages::CellWord(u64::from(symbol.0))))`
/// @2a207464c:crates/ryo/languages/typescript/src/domain/syntax/reading.rs:107).
fn t<L: Lookup>(l: &L) -> usize {
    <&[u8]>::from(l.text(TextId::from(u32::MAX))).len()
}

/// Ledger L11 (consumer form): python's table laws walk the kinds present in a finished tree (mirrors `let present =
/// node_table::kinds_present(table);` @2a207464c:crates/ryo/languages/python/src/fixtures/table_laws.rs:144).
fn kinds_present(tree: &FileTree) -> usize {
    tree.kinds_present().kinds().count()
}

/// Ledger L11 (consumer form, the presence half): a kind's bit read through `ryo_language::Presence` (mirrors
/// `.is_some_and(|word| word.0 >> (kind % 64) & 1 == 1);` @2a207464c:crates/ryo/languages/python/src/fixtures/table_laws.rs:162).
fn kind_is_present(tree: &FileTree, bits: KindBits) -> bool {
    tree.kinds_present().presence_of(bits) == ryo_language::Presence::Present
}

/// A callback for the catalog's family macro (ledger L19).
macro_rules! count_relations {
    ($( $family:ident { $( $variant:ident $method:ident $row:ident $column:ident ; )* } )*) => {
        const _: &[(&str, ryo_language::Relation)] = &[
            $($( (stringify!($method), ryo_language::Relation::$variant), )*)*
        ];
    };
}

// Ledger L19 (proof): `each_relation!` is reached by path through `ryo_language`'s re-export (mirrors `macro_rules!
// each_relation` @2a207464c:crates/ryo/crates/relations/src/domain/catalog/service.rs:11).
ryo_language::each_relation!(count_relations);
count_relations!(syntax { SyntaxChild syntax_child SyntaxChildRow SyntaxChildColumn; });

/// M2.91. Project every manifest requested by the caller, including a request with no selected files.
fn project_manifest<P: ProjectUseCase>(project: &P, request: &ProjectRequest, words: &mut Symbols, collect: &mut ryo_language::contract::Collect) -> Result<Resolved, ProjectError> {
    ryo_language::contract::project_rows(project, request, words, collect)
}

/// M3.36. Consume each demanded embedded relation before the numbered file and its word layer expire.
fn embedded<W: WalkUseCase>(walk: W, kit: impl Instruments, request: WalkRequest<'_>, needs: RelationNeeds<'_>,
    projected: &[ryo_language::Relation], project: &dyn ryo_language::FileProject, tree: &mut FileTree,
    symbols: &mut Symbols, collect: &mut ryo_language::contract::Collect) -> Result<(), Box<dyn std::error::Error>> {
    use ryo_language::{WalkEngine, TableRead};
    let numbered = NumberedWalk::new(walk, kit)?;
    numbered.open().visit(request, needs, &[], project, tree, symbols, &mut |file, _| {
        for &relation in projected {
            collect.clear();
            file.facts.fill(relation, &Demand::Exists, file.fact_words, collect.fill(relation));
            std::hint::black_box(collect.read(relation).rows());
        }
    })?;
    Ok(())
}

/// M2.113. The shared expected-name constructor is usable in local constant fixture rows.
const EXPECTED_ALPHA: ryo_language::contract::ExpectedText = ryo_language::contract::name(
    ryo_language::contract::ExpectedName::literal(b"alpha"));

/// M1.3/M3.40. Check recorded points through the language fixture re-export.
fn checked_points() {
    let kit = ryo_language::RecordingInstruments::new();
    let point = "python.walk.syntax".into();
    let start = kit.enter(point);
    kit.leave(start, 0.into(), 0.into());
    ryo_language::reports_every_point(&kit.events(), &[point]);
}

/// M2.89. Render one request in the supplied file word space.
fn scalar(source: &mut dyn ryo_language::FactSource, request: RenderRequest<'_>, words: &mut Dictionary)
    -> Result<RenderOutcome, WalkError> {
    source.render(request, words)
}

/// Expand in the Python package's supplemental fit target to exercise its private-language fixture surface.
#[macro_export]
macro_rules! python_fixture_probes {
    () => {
        /// Exercise the Python selector, grown source and real visitor fill with one caller-owned layer.
        fn python_fixtures(kit: impl Instruments, text: ryo_language::contract::FixtureText<'_>,
            settings: lang::settings::parser_settings::value::PythonParserSettings,
            grown: &lang::fixtures::grown::GrownSource, path: SourcePath<'_>, tree: &mut FileTree,
            relation: ryo_language::Relation) -> Result<(), Box<dyn std::error::Error>> {
            let linked = lang::linked_with_settings(settings, kit.clone())?;
            let selected = lang::fixtures::configuration::select(text, kit.clone());
            let selected = selected.map_err(|_| WalkError::Unsupported)?;
            let connection = match &selected {
                ryo_language::contract::ConfiguredFixture::Inherit => &linked,
                ryo_language::contract::ConfiguredFixture::Configured(override_link) => override_link,
            };
            std::hint::black_box(connection.name());
            let bytes: ByteSlice<'_> = grown.bytes();
            let walk = lang::fixtures::walk(kit);
            let mut words = lang::fixtures::walking::walk_words(&walk)?.words;
            let mut collect = ryo_language::contract::Collect::new(ryo_language::CountingStore::new());
            lang::fixtures::walking::walked(&walk, path, bytes, &[relation], tree, &mut Default::default(), &mut |file| {
                file.facts.fill(relation, &Demand::Exists, &mut words, collect.fill(relation));
            })?;
            Ok(())
        }
    };
}

/// M1.23 and M1.25. A language manifest item has closed membership; the kit returns cloneable kind vocabularies.
fn catalog_witness(port: &impl ryo_language::LanguagePort) {
    let _: ryo_language::CatalogMembership = ([] as [Package; 0]).into();
    let vocabularies = port.kind_vocabularies();
    assert_eq!(vocabularies.clone(), vocabularies);
}

/// Finding 14. The contract kit implements ExpectedRow for the shared syntax-child fixture.
fn shared_expected(row: ryo_language::contract::SyntaxChildExpectedRow) -> ryo_language::contract::Expected {
    ryo_language::contract::expected_rows(&[row])
}

/// Finding 1. The named fill lends its sink and reader against the declaration the walk received.
fn named_rows(facts: &mut dyn ryo_language::FactSource, request: NamedRequest<'_, '_>,
    collect: &mut ryo_language::contract::Collect) -> Result<usize, WalkError> {
    use ryo_language::TableRead;
    let relation = request.relation;
    facts.named(request, collect.fill_named(relation))?;
    Ok(usize::from(collect.read_named(relation).rows()))
}

/// Finding 28. A concrete file writer or a generic recording writer accepts the traversal's token.
fn write_token(out: &mut impl ryo_language::TreeWrite, kind: KindBits, field: ryo_language::FieldCode,
    start: ryo_language::Offset, end: ryo_language::Offset) {
    out.token(kind, field, start, end);
}

/// Findings 12 and 19. Expand against the concrete package’s public project fixtures.
#[macro_export]
macro_rules! project_fixture_probe {
    ($maker:ident) => {
        /// Project the whole requested manifest set through the public language fixture.
        fn project_fixture(request: &ProjectRequest, words: &mut Symbols,
            collect: &mut ryo_language::contract::Collect) -> Result<Resolved, ProjectError> {
            let project = lang::fixtures::contracts::$maker(InstrumentsOff::new());
            project_manifest(&project, request, words, collect)
        }
    };
}
