//! Local test-support contract types owned by the Python language provider.
use ryo_language::BindingRead;
use ryo_language::BindingShadow;
use ryo_language::CellKind;
use ryo_language::Column;
use ryo_language::ConstantKey;
use ryo_language::Count;
use ryo_language::ExpressionShape;
use ryo_language::ExpressionType;
use ryo_language::FileColumns;
use ryo_language::FileSummary;
use ryo_language::FrozenDictionary;
use ryo_language::Function;
use ryo_language::Inherits;
use ryo_language::LookupScope;
use ryo_language::RawFormatSegment;
use ryo_language::Reference;
use ryo_language::Resolves;
use ryo_language::Scope;
use ryo_language::TokenLink;
use ryo_language::TreeReadServicePort as TreeRead;
use ryo_language::author::errors::FixedNamesError;
use ryo_language::author::schema::CheckedNames;
use ryo_language::connection::concepts::facts::interface::{
    CatalogFillServicePort as _, FileFactsServicePort,
};
use ryo_language::connection::concepts::fillers::interface::FillersServicePort as Fillers;
use ryo_language::connection::concepts::parsed_file_visit::interface::ParsedVisitServicePort;
use ryo_language::connection::concepts::parsed_file_visit::types::ParsedFile;
use ryo_language::connection::concepts::typed_reader::interface::{
    ConsumeServicePort, NumberedConsumerServicePort, VisitServicePort as _,
};
use ryo_language::connection::concepts::typed_reader::types::NumberedFile;
use ryo_language::connection::concepts::walk_engine::interface::NumberedReaderServicePort;
use ryo_language::connection::errors::WalkError;
use ryo_language::project::concepts::linked::interface::LinkedServicePort;
use ryo_language::walk::concepts::numbered::interface::NumberedServicePort;
use ryo_language::walk::concepts::walk_provider::interface::WalkProviderServicePort;
use ryo_language::walk::concepts::walk_provider::interface::WalkServicePort as _;
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

use super::reading as super_reading;
use super::reading::{Cell, Expected};
use crate::domain::dependencies::interface::DependenciesServicePort;
use crate::domain::module_context::interface::ModuleContextServicePort as _;
use crate::domain::packages::interface::PackagesServicePort;
use crate::domain::unresolved_names::interface::UnresolvedNamesServicePort as _;
use crate::domain::unresolved_names::types::Unresolved;
use crate::outbound::manifest_reading::interface::RequirementPorts;
use crate::outbound::module_context::interface::ModuleContextOutboundPort;
use ryo_language::CatalogMembership;
use ryo_language::CatalogServicePort as Catalog;
use ryo_language::CellColumn;
use ryo_language::CellWord;
use ryo_language::CellsServicePort as Cells;
use ryo_language::ColumnNumber;
use ryo_language::ColumnSet;
use ryo_language::Demand;
use ryo_language::Dictionary;
use ryo_language::FileId;
use ryo_language::Instruments;
use ryo_language::InternServicePort as Dictionaries;
use ryo_language::KindBits;
use ryo_language::MeasurementCount;
use ryo_language::OutcomeName;
use ryo_language::PointName;
use ryo_language::Position;
use ryo_language::Relation;
use ryo_language::RelationsItem;
use ryo_language::Symbol;
use ryo_language::TableFillServicePort as TableFill;
use ryo_language::TextBytes;
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::author::types::ByteSlice;
use ryo_language::author::types::SourcePath;
use ryo_language::connection::types::FactAnswer;
use ryo_language::connection::types::LanguageConnection;
use ryo_language::connection::types::LanguageNaming;
use ryo_language::connection::types::NoteRequest;
use ryo_language::connection::types::VisitRequest;
use ryo_language::connection::types::WalkRequest;
use ryo_language::connection::types::WordRequest;
use ryo_language::connection::types::{FieldRequest, FillDemand};

/// Quiet `Instruments` implementation for unit tests.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct QuietKit;

impl Instruments for QuietKit {
    type Start = ();

    fn enter(&self, _point: PointName) -> Self::Start {}

    fn leave(&self, _start: Self::Start, _counts: &[MeasurementCount]) {}

    fn outcome(&self, _point: PointName, _outcome: OutcomeName) {}
}

/// Assemble the production package policy for provider tests.
pub(crate) fn packages() -> impl PackagesServicePort + Clone + Send + Sync {
    crate::domain::packages::factory::new(crate::domain::patterns::factory::new(QuietKit), QuietKit)
}

/// The vocabulary selected for a direct reference without a package name.
pub(crate) fn unnamed_requirement() -> Symbol {
    crate::domain::unresolved_names::factory::new(ryo_provider_fixtures::terms(QuietKit), QuietKit)
        .unknown(Unresolved::UnnamedRequirement)
}

/// Assemble the production dependency policy for provider tests.
pub(crate) fn dependencies() -> impl DependenciesServicePort + Clone + Send + Sync {
    requirement_ports().dependencies
}

/// Use one package policy for requirement decoding and dependency resolution.
pub(crate) fn requirement_ports() -> RequirementPorts<
    impl PackagesServicePort + Clone + Send + Sync,
    impl DependenciesServicePort + Clone + Send + Sync,
> {
    let packages = packages();
    RequirementPorts {
        dependencies: crate::domain::dependencies::factory::new(
            packages.clone(),
            unnamed_requirement(),
            QuietKit,
        ),
        packages,
    }
}

/// Text showing a single syntax kind in fixture verification.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SampleText(pub(crate) &'static str);

/// Reason why a syntax kind is unread in fixture verification.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Why(pub(crate) &'static str);

/// Name of a syntax kind in fixture verification.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct KindName(pub(crate) Box<str>);

/// How a syntax kind is demonstrated or marked unreachable.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Sample {
    /// Shown by a small valid Python snippet producing a node.
    Node(SampleText),
    /// Shown by a small valid Python snippet producing a token.
    Token(SampleText),
    /// Cannot be produced or is not read; cites why.
    Unread(Why),
}

/// One kind paired with its bits and how it is shown.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct KindSample {
    /// Kind name.
    pub(crate) kind: KindName,
    /// Kind bits.
    pub(crate) bits: KindBits,
    /// Sample or unreachable reason.
    pub(crate) sample: Sample,
}

/// Placeholder for expected manifest rows in local fixture wiring.
#[derive(Clone, Debug, Default)]
pub(crate) struct ManifestExpected;

/// Placeholder for unfilled column reasons in local fixture wiring.
#[derive(Clone, Debug, Default)]
pub(crate) struct Unfilled;

/// Configured Python connection produced by fixture target selection.
pub(crate) struct ConfiguredFixture<W, P> {
    /// Linked Python language connection under the selected parser settings.
    pub(crate) language: LanguageConnection<W, P>,
}

/// Outcome of inspecting a fixture source for `# parse_options`.
pub(crate) enum SelectedFixture<W, P> {
    /// No target-version option was declared; retain the caller's default.
    Inherit,
    /// Explicit target-version option was declared and linked.
    Configured(ConfiguredFixture<W, P>),
}

/// Fixture bundle gathered by `crate::fixtures::expected`.
#[derive(Default)]
pub(crate) struct Fixtures {
    /// Every syntax kind and how it is shown.
    pub(crate) kinds: Vec<KindSample>,
    /// Expected tree-relation rows.
    pub(crate) relations: Vec<Expected>,
    /// Expected manifest-relation rows.
    pub(crate) manifests: Vec<ManifestExpected>,
    /// Unfilled column reasons.
    pub(crate) unfilled: Vec<Unfilled>,
}

/// Lends a string slice as a `ByteSlice` without allocating.
#[must_use = "caller passes the borrowed bytes into a walk request"]
pub(crate) fn bytes_of(text: &str) -> ByteSlice<'_> {
    ByteSlice::from(text.as_bytes())
}

/// Column-buffered `TableFill` sink with spare-vector reuse for unit tests.
#[derive(Debug, Default)]
pub(crate) struct ColumnSink {
    /// Completed column buffers in declaration order.
    pub(crate) columns: Vec<Vec<CellWord>>,
    /// Recycled spare buffers handed back to `take` on subsequent fills.
    pub(crate) spare: Vec<Vec<CellWord>>,
    /// Number of `take` calls since creation or the last recycle.
    pub(crate) takes: usize,
    /// Number of `column` calls since creation or the last recycle.
    pub(crate) puts: usize,
}

impl ColumnSink {
    /// Reclaims filled column vectors into `spare` with capacity preserved for the next fill.
    pub(crate) fn recycle(&mut self) {
        self.takes = 0_usize;
        self.puts = 0_usize;
        while let Some(mut column) = self.columns.pop() {
            column.clear();
            self.spare.push(column);
        }
    }
}

impl TableFill for ColumnSink {
    fn take(&mut self) -> CellColumn {
        CellColumn({
            self.takes = self.takes.saturating_add(1_usize);
            self.spare.pop().unwrap_or_default()
        })
    }

    fn column(&mut self, cells: CellColumn) {
        let cells = cells.0;
        self.puts = self.puts.saturating_add(1_usize);
        self.columns.push(cells);
    }
}

/// A single visit's complete answer and decoded table.
pub(crate) struct Reading {
    /// The catalog relation whose numbering defines the comparison.
    pub(crate) relation: Relation,
    /// Includes the cause and missing scope for incomplete files.
    pub(crate) answer: FactAnswer,
    /// Rows in reader order, retaining repeated occurrences.
    pub(crate) rows: Vec<Vec<Cell>>,
}

/// A catalog column and its independently specified fixture value.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Key<'a> {
    /// Column ordinal in the requested relation.
    pub(crate) column: ColumnNumber,
    /// DFS node number or symbol spelling from the expected table.
    pub(crate) value: &'a Cell,
}

/// Run a relation on an already linked worker with separately instrumented tree storage.
pub(crate) struct RelationProbe<C, D, W, P> {
    /// Storage for fixture key spellings.
    dictionaries: D,
    /// Cell encoder chosen by the test edge.
    cells: C,
    /// The worker chosen at the test edge.
    language: LanguageConnection<W, P>,
}

impl<C: Cells, D: Dictionaries, W: NumberedServicePort, P: LinkedServicePort>
    RelationProbe<C, D, W, P>
{
    /// Bind worker and storage before selecting any input.
    pub(crate) fn new(dictionaries: D, language: LanguageConnection<W, P>, cells: C) -> Self {
        Self {
            dictionaries,
            cells,
            language,
        }
    }

    /// Encode the fixture key in the current visit's tree and word dictionary.
    fn demand(
        &self,
        selector: Key<'_>,
        file: FileId,
        dfs: &[u32],
        words: &mut Dictionary,
    ) -> Demand {
        let value = match selector.value {
            Cell::Node(node) => {
                let position = dfs
                    .iter()
                    .position(|place| place == node)
                    .and_then(|index| u32::try_from(index).ok())
                    .expect("fixture key outside the visited tree");
                u64::from(self.cells.node_id(file, Position::from(position)))
            }
            Cell::Name(text) => u64::from(u32::from(
                self.dictionaries
                    .intern(words, TextBytes::from(text.as_bytes())),
            )),
            Cell::Unlocated
            | Cell::Unknown(_)
            | Cell::File(_)
            | Cell::Span(..)
            | Cell::Number(_)
            | Cell::Flag(_) => panic!("unsupported fixture key {:?}", selector.value),
        };
        Demand::Key {
            column: selector.column,
            key: CellWord::from(value),
        }
    }

    /// Request every column of the catalog relation through the production worker.
    pub(crate) fn reading<Item>(&self, shown: &str, source: &str) -> Reading
    where
        Item: RelationsItem,
        CatalogMembership: From<[Item; 0]>,
    {
        self.read::<Item>(shown, source, None)
    }

    /// Request rows matching one independently selected key through the production worker.
    pub(crate) fn keyed<Item>(&self, shown: &str, source: &str, key: Key<'_>) -> Reading
    where
        Item: RelationsItem,
        CatalogMembership: From<[Item; 0]>,
    {
        self.read::<Item>(shown, source, Some(key))
    }

    /// Visit the file once and retain the worker's answer and all decoded rows.
    fn read<Item>(&self, shown: &str, source: &str, key: Option<Key<'_>>) -> Reading
    where
        Item: RelationsItem,
        CatalogMembership: From<[Item; 0]>,
    {
        let walk = &self.language.as_ref().walk;
        let relation = Item::RELATION;
        assert_eq!(
            walk.coverage(relation),
            ryo_language::connection::types::Coverage::Answers
        );
        let mut reader = walk.open();

        let mut symbols = Symbols::default();
        let kinds = Catalog::kinds(&ryo_provider_fixtures::catalog(QuietKit), relation);
        assert_eq!(kinds, Item::KINDS);

        let file_id = FileId::from(0_u32);
        let request = VisitRequest {
            request: WalkRequest {
                path: SourcePath::from(shown),
                file: file_id,
                source: ByteSlice::from(source.as_bytes()),
                fields: FieldRequest::Wanted,
                fills: FillDemand::Unwanted,
            },
            naming: LanguageNaming::Detected,
            notes: NoteRequest::Unwanted,
            words: WordRequest::Wanted,
        };
        let mut reading = ReadingRequest {
            owner: self,
            relation,
            key,
            shown,
            source,
            result: None,
        };
        visit(&mut reader, request, &mut symbols, &mut reading).expect("failed to walk");
        reading.result.expect("no visit for")
    }
}

/// Bind both package resolution paths to the test worker.
pub(crate) fn module_context() -> impl ModuleContextOutboundPort {
    let context = crate::domain::module_context::factory::new(QuietKit);
    let inventory = context.inventory();
    crate::outbound::module_context::adapters::filesystem::factory::new(
        context, inventory, QuietKit,
    )
}

/// Checks a delivery while its tree, dictionary and facts are live.
struct ReadingRequest<'a, C, D, W, P> {
    owner: &'a RelationProbe<C, D, W, P>,
    relation: Relation,
    key: Option<Key<'a>>,
    shown: &'a str,
    source: &'a str,
    result: Option<Reading>,
}
impl<C: Cells, D: Dictionaries, W: NumberedServicePort, P: LinkedServicePort> Receive
    for ReadingRequest<'_, C, D, W, P>
{
    fn receive<F>(&mut self, file: NumberedFile<'_>, facts: &mut F, _symbols: &mut Symbols)
    where
        F: FileFactsServicePort,
    {
        let Self {
            relation,
            key,
            shown,
            source,
            ..
        } = *self;
        let file_id = FileId::from(0_u32);
        let walk = &self.owner.language.as_ref().walk;
        let kinds = Catalog::kinds(&ryo_provider_fixtures::catalog(QuietKit), relation);
        let width = kinds.len();
        let dfs = super_reading::dfs_order_map(file.tree);
        let demand = if let Some(selector) = key {
            self.owner.demand(selector, file_id, &dfs, file.fact_words)
        } else {
            let columns = (0..width)
                .map(|idx| ColumnNumber::from(u32::try_from(idx).expect("column fits")))
                .collect();
            Demand::Columns(ColumnSet(columns))
        };
        let mut sink = ColumnSink::default();
        let answer = F::Fill::from((facts, &mut sink)).fill(relation, &demand, file.fact_words);
        assert_eq!(sink.columns.len(), width);
        let decoded = super_reading::reading(
            &sink.columns,
            kinds,
            &*file.fact_words,
            source.as_bytes(),
            shown,
            walk.unknown_reasons(),
        );
        // Annotation evaluation uses table positions. Other fixtures use DFS numbering.
        let rows = if relation == Relation::AnnotationEvaluation {
            decoded
        } else {
            super_reading::remap_nodes(decoded, &dfs)
        };
        assert!(
            self.result
                .replace(Reading {
                    relation,
                    answer,
                    rows
                })
                .is_none(),
            "duplicate visit for {shown}"
        );
    }
}
/// A unit assertion borrowing the active file's typed facts.
pub(crate) trait Receive {
    /// Inspect a single delivery before the file is released.
    fn receive<F>(&mut self, file: NumberedFile<'_>, facts: &mut F, symbols: &mut Symbols)
    where
        F: FileFactsServicePort;
}
/// Binds one set of assertions to a numbered reader.
struct Consumer<'a, C>(&'a mut C);
/// The reader lends its own facts, which cannot escape this visit.
struct Receiving<'a, C, F>(&'a mut C, &'a mut F);
impl<C: Receive> NumberedConsumerServicePort for Consumer<'_, C> {
    type Session<'a, F: FileFactsServicePort + 'a>
        = Receiving<'a, C, F>
    where
        Self: 'a;
}
impl<'a, C, F> From<(&'a mut Consumer<'_, C>, &'a mut F)> for Receiving<'a, C, F> {
    fn from((consumer, facts): (&'a mut Consumer<'_, C>, &'a mut F)) -> Self {
        Self(&mut *consumer.0, facts)
    }
}
impl<C: Receive, F: FileFactsServicePort> ConsumeServicePort for Receiving<'_, C, F> {
    fn consume(self, file: NumberedFile<'_>, symbols: &mut Symbols) {
        self.0.receive(file, self.1, symbols);
    }
}
/// Execute the request against the real numbered session.
pub(crate) fn visit<R, C>(
    reader: &mut R,
    request: VisitRequest<'_>,
    symbols: &mut Symbols,
    assertions: &mut C,
) -> Result<(), WalkError>
where
    R: NumberedReaderServicePort,
    C: Receive,
{
    R::Session::from((reader, &mut Consumer(assertions))).visit(request, symbols)
}

// Per-table reservation failures and one-pass observations on real file visits.

/// Local reservation script. Only the request size changes; the real Vec performs the refusal.
#[derive(Clone, Debug, Default)]
pub(crate) struct KeyReservations {
    /// Override the class count in the real preflight for this table only.
    pub(crate) class_count: Option<Count>,
    /// Stage the next word with an impossible reservation after this many pushes.
    pub(crate) refuse_after: Option<usize>,
    /// Number of committed slots visible immediately before each attempted push.
    pub(crate) committed: Vec<usize>,
}

impl KeyReservations {
    /// Observe only an explicitly armed file.
    pub(crate) fn pending<Class>(&mut self, additional: Count, classes: &[Option<Class>]) -> Count {
        let Some(limit) = self.refuse_after else {
            return additional;
        };
        let attempt = self.committed.len();
        self.committed.push(classes.iter().flatten().count());
        if attempt == limit {
            Count::from(usize::MAX)
        } else {
            additional
        }
    }
}

/// Observe entry and exit on the worker's own pass, with no process-wide state.
#[derive(Clone, Debug)]
pub(crate) struct KeyObservation {
    point: PointName,
    preparation: PointName,
    events: Arc<AtomicUsize>,
}

impl KeyObservation {
    pub(crate) fn new(point: PointName) -> Self {
        Self {
            point,
            preparation: PointName::from(
                "ryo_python::domain::model::service::KeyTablePreparer.prepare_key_table",
            ),
            events: Arc::default(),
        }
    }
    pub(crate) fn check(&self) {
        assert_eq!(self.events.load(Ordering::SeqCst), 4);
    }
}

impl Instruments for KeyObservation {
    type Start = PointName;
    fn enter(&self, point: PointName) -> Self::Start {
        let slot = self.events.fetch_add(1, Ordering::SeqCst);
        assert_eq!([self.point, self.preparation].get(slot), Some(&point));
        point
    }
    fn leave(&self, start: Self::Start, counts: &[MeasurementCount]) {
        let slot = self.events.fetch_add(1, Ordering::SeqCst);
        assert_eq!(
            [None, None, Some(self.preparation), Some(self.point)].get(slot),
            Some(&Some(start))
        );
        assert_eq!(counts.len(), 0);
    }
    fn outcome(&self, _point: PointName, _outcome: OutcomeName) {}
}

// Walking a source with the language's walk, for unit tests: element counts, declared key columns,
// seeded fixed-name dictionaries, and generic `ParsedVisitServicePort` runners.

/// How many elements the file's own tree has in the walk's table: its nodes, then its tokens; the embedded segments follow.
#[must_use = "caller bounds own-tree scans using this count"]
pub(crate) fn walked_own_count(table: &FileColumns) -> usize {
    usize::try_from(u32::from(FileSummary::from(table).own_end)).unwrap_or(usize::MAX)
}

/// The key columns the catalog declares of a relation, in its order: each with its place in a row and what it holds.
#[must_use = "caller tests keyed fill against these declared key columns"]
pub(crate) fn declared_keys(relation: Relation) -> Vec<(Column, usize, CellKind)> {
    /// Extracts `(Column, index, CellKind)` for a single `RelationsItem` type.
    fn of_item<T>(wrap: impl Fn(T::Column) -> Column) -> Vec<(Column, usize, CellKind)>
    where
        T: RelationsItem,
        CatalogMembership: From<[T; 0]>,
    {
        T::KEYS
            .iter()
            .filter_map(|key| {
                let place = T::TYPED_COLUMNS
                    .iter()
                    .position(|column| wrap(*column) == *key)?;
                let kind = T::KINDS.get(place)?;
                Some((*key, place, *kind))
            })
            .collect()
    }
    let declared = if relation == Relation::BindingRead {
        of_item::<BindingRead>(Column::BindingRead)
    } else if relation == Relation::BindingShadow {
        of_item::<BindingShadow>(Column::BindingShadow)
    } else if relation == Relation::ConstantKey {
        of_item::<ConstantKey>(Column::ConstantKey)
    } else if relation == Relation::ExpressionShape {
        of_item::<ExpressionShape>(Column::ExpressionShape)
    } else if relation == Relation::ExpressionType {
        of_item::<ExpressionType>(Column::ExpressionType)
    } else if relation == Relation::Function {
        of_item::<Function>(Column::Function)
    } else if relation == Relation::Inherits {
        of_item::<Inherits>(Column::Inherits)
    } else if relation == Relation::LookupScope {
        of_item::<LookupScope>(Column::LookupScope)
    } else if relation == Relation::RawFormatSegment {
        of_item::<RawFormatSegment>(Column::RawFormatSegment)
    } else if relation == Relation::Reference {
        of_item::<Reference>(Column::Reference)
    } else if relation == Relation::Resolves {
        of_item::<Resolves>(Column::Resolves)
    } else if relation == Relation::Scope {
        of_item::<Scope>(Column::Scope)
    } else if relation == Relation::TokenLink {
        of_item::<TokenLink>(Column::TokenLink)
    } else {
        Vec::new()
    };
    let catalog = ryo_provider_fixtures::catalog(QuietKit);
    assert!(
        declared
            .iter()
            .map(|(column, _, _)| column)
            .eq(catalog.key_columns(relation)),
        "key fixture out of sync for {relation:?}"
    );
    for (column, place, kind) in &declared {
        assert_eq!(catalog.columns(relation).get(*place), Some(column));
        assert_eq!(catalog.kinds(relation).get(*place), Some(kind));
    }
    declared
}

/// Builds a `Demand` asking for every column of `relation`.
#[must_use = "caller passes this demand to FactSource::fill"]
pub(crate) fn whole_demand(relation: Relation) -> Demand {
    let count = ryo_provider_fixtures::catalog(QuietKit)
        .kinds(relation)
        .len();
    let cols: Box<[ColumnNumber]> = (0..count)
        .map(|idx| ColumnNumber::from(u32::try_from(idx).unwrap_or(u32::MAX)))
        .collect();
    Demand::Columns(ColumnSet(cols))
}

/// A worker's words for the files `walk` lends, seeded with the language's fixed vocabulary names.
///
/// # Errors
///
/// Returns `FixedNamesError` if the language's fixed names are duplicated or empty.
pub(crate) fn walk_words<W>(walk: &W) -> Result<Dictionary, FixedNamesError>
where
    W: Fillers<Instruments = QuietKit>,
{
    let names = walk.vocabulary().fixed;
    let _checked = CheckedNames::try_from(names.0.as_slice())?;
    let dictionaries = ryo_provider_fixtures::dictionaries(QuietKit);
    let mut base_words = Dictionaries::layer(&dictionaries, &FrozenDictionary::default());
    let _empty = Dictionaries::intern(&dictionaries, &mut base_words, TextBytes::from(&b""[..]));
    for &name in &names.0 {
        let text: &str = name.into();
        let _id = Dictionaries::intern(
            &dictionaries,
            &mut base_words,
            TextBytes::from(text.as_bytes()),
        );
    }
    let frozen = Dictionaries::freeze(&dictionaries, base_words);
    Ok(Dictionaries::layer(&dictionaries, &frozen))
}

/// No-op `ParsedVisitServicePort` for tests that only inspect the written `FileColumns`.
pub(crate) struct NoopVisit;

impl<W: Fillers<Instruments = QuietKit>> ParsedVisitServicePort<W> for NoopVisit {
    fn visit<'file>(&mut self, _file: ParsedFile<'file, &mut W::File<'file>>)
    where
        W: 'file,
    {
    }
}

/// Walks `bytes` with `walk` as file 0 and hands the lent file to `visit`.
///
/// # Errors
///
/// Returns `WalkError` if the language refuses to walk the file.
pub(crate) fn walked_with<W, V>(
    walk: &W,
    path: &str,
    bytes: &[u8],
    table: &mut impl TreeRead,
    scratch: &mut W::Scratch,
    visit: &mut V,
) -> Result<(), WalkError>
where
    W: WalkProviderServicePort<Instruments = QuietKit>,
    V: ParsedVisitServicePort<W>,
{
    let builder = TreeRead::writer(table, W::KIND_COUNT);
    W::UseCase::from((walk, builder, scratch, visit)).walk(WalkRequest {
        path: SourcePath::from(path),
        file: FileId::from(0_u32),
        source: ByteSlice::from(bytes),
        fields: FieldRequest::Wanted,
        fills: FillDemand::Unwanted,
    })
}

/// Walks `bytes` with `walk` as file 0 without filling any relations.
///
/// # Errors
///
/// Returns `WalkError` if the language refuses to walk the file.
pub(crate) fn walked<W>(
    walk: &W,
    path: &str,
    bytes: &[u8],
    table: &mut impl TreeRead,
    scratch: &mut W::Scratch,
) -> Result<(), WalkError>
where
    W: WalkProviderServicePort<Instruments = QuietKit>,
{
    let mut noop = NoopVisit;
    walked_with(walk, path, bytes, table, scratch, &mut noop)
}
