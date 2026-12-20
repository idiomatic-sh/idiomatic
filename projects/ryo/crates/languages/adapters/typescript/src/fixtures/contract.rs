//! Local test-support contract types owned by the TypeScript language provider.
use super::reading as super_reading;
use super::reading::{Cell, Expected};
use ryo_language::CatalogMembership;
use ryo_language::connection::concepts::facts::interface::{
    CatalogFillServicePort as _, FileFactsServicePort,
};
use ryo_language::connection::concepts::typed_reader::interface::{
    ConsumeServicePort, NumberedConsumerServicePort, VisitServicePort as _,
};
use ryo_language::connection::concepts::typed_reader::types::NumberedFile;
use ryo_language::connection::concepts::walk_engine::interface::{
    NumberedReaderServicePort, WalkEngineServicePort,
};
use ryo_language::connection::types::Coverage;
use ryo_language::{CellKind, Relation, UnknownName};

use ryo_language::CatalogServicePort as _;
use ryo_language::CellColumn;
use ryo_language::CellWord;
use ryo_language::ColumnNumber;
use ryo_language::ColumnSet;
use ryo_language::Demand;
use ryo_language::Dictionary;
use ryo_language::FileId;
use ryo_language::Instruments;
use ryo_language::KindBits;
use ryo_language::MeasurementCount;
use ryo_language::OutcomeName;
use ryo_language::PointName;
use ryo_language::RelationsItem;
use ryo_language::TableFillServicePort as TableFill;
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::author::types::ByteSlice;
use ryo_language::author::types::SourcePath;
use ryo_language::connection::errors::WalkError;
use ryo_language::connection::types::FactAnswer;
use ryo_language::connection::types::FieldRequest;
use ryo_language::connection::types::LanguageConnection;
use ryo_language::connection::types::LanguageNaming;
use ryo_language::connection::types::NoteRequest;
use ryo_language::connection::types::VisitRequest;
use ryo_language::connection::types::WalkRequest;
use ryo_language::connection::types::WordRequest;

/// Quiet `Instruments` implementation for unit tests.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct QuietKit;

impl Instruments for QuietKit {
    type Start = ();

    fn enter(&self, _point: PointName) -> Self::Start {}

    fn leave(&self, _start: Self::Start, _counts: &[MeasurementCount]) {}

    fn outcome(&self, _point: PointName, _outcome: OutcomeName) {}
}

/// Text showing a single syntax kind in fixture verification.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SampleText(pub(crate) &'static str);

/// Reason why a syntax kind or column is unread in fixture verification.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Why(pub(crate) &'static str);

/// Name of a syntax kind in fixture verification.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct KindName(pub(crate) Box<str>);

/// How a syntax kind is demonstrated or marked unreachable.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Sample {
    /// Shown by a small valid TypeScript snippet producing a node.
    Node(SampleText),
    /// Shown by a small valid TypeScript snippet producing a token.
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

/// Placeholder for expected manifest rows in local unit-test fixture wiring.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct ManifestExpected;

/// Placeholder for unfilled column reasons in local unit-test fixture wiring.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Unfilled;

/// Bundle of fixtures assembled for local unit-test checks.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Fixtures {
    /// Demonstrated kinds.
    pub(crate) kinds: Vec<KindSample>,
    /// Expected relation entries.
    pub(crate) relations: Vec<Expected>,
    /// Expected manifest entries.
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
}

impl TableFill for ColumnSink {
    fn take(&mut self) -> CellColumn {
        CellColumn(self.spare.pop().unwrap_or_default())
    }

    fn column(&mut self, cells: CellColumn) {
        let cells = cells.0;
        self.columns.push(cells);
    }
}

/// Summary of rows and columns produced by reading one sample through a `FillItem`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Reading {
    /// Complete coverage or exact evidence for the missing rows.
    pub(crate) answer: FactAnswer,
    /// Decoded rows, including duplicates.
    pub(crate) rows: Vec<Vec<Cell>>,
    /// Number of columns written for the item's relation.
    pub(crate) columns: usize,
}

/// Run a relation on an already linked worker with separately instrumented tree storage.
pub(crate) struct RelationProbe<W, P> {
    /// The worker chosen at the test edge.
    language: LanguageConnection<W, P>,
}

impl<W: WalkEngineServicePort, P> RelationProbe<W, P> {
    /// Bind worker and storage before selecting any input.
    pub(crate) fn new(language: LanguageConnection<W, P>) -> Self {
        Self { language }
    }

    /// Walks `source` as `path` through `language` and fills relation `R` into a column sink.
    ///
    /// # Errors
    ///
    /// Returns `WalkError` if walking `source` fails.
    pub(crate) fn reading<R>(
        &self,
        path: SourcePath<'_>,
        source: SampleText,
    ) -> Result<Reading, WalkError>
    where
        R: RelationsItem,
        CatalogMembership: From<[R; 0]>,
    {
        let walk = self.language.as_ref().walk.as_ref();
        assert_eq!(walk.coverage(R::RELATION), Coverage::Answers);
        let mut reader = walk.open();

        let mut symbols = Symbols::default();
        let relation = R::RELATION;
        let kinds = ryo_provider_fixtures::catalog(QuietKit).kinds(relation);
        let width = kinds.len();
        let cols: Box<[ColumnNumber]> = (0..width)
            .map(|idx| ColumnNumber::from(u32::try_from(idx).unwrap_or(u32::MAX)))
            .collect();
        let demand = Demand::Columns(ColumnSet(cols));
        let request = VisitRequest {
            request: WalkRequest {
                path,
                file: FileId::from(0_u32),
                source: ByteSlice::from(source.0.as_bytes()),
                fields: FieldRequest::Wanted,
                fills: walk.fill_demand(relation),
            },
            naming: LanguageNaming::Detected,
            notes: NoteRequest::Unwanted,
            words: WordRequest::Wanted,
        };
        assert_eq!(width, R::TYPED_COLUMNS.len());
        let mut probe = Probe {
            path,
            source,
            unknowns: walk.unknown_reasons(),
            kinds,
            relation,
            demand,
            summary: None,
        };
        visit(&mut reader, request, &mut symbols, &mut probe)?;
        Ok(probe.summary.expect("the walk must visit the file"))
    }
}
/// Bind the file probe to the admitted reader.
fn visit<R>(
    reader: &mut R,
    request: VisitRequest<'_>,
    symbols: &mut Symbols,
    probe: &mut Probe<'_>,
) -> Result<(), WalkError>
where
    R: NumberedReaderServicePort,
{
    R::Session::from((reader, probe)).visit(request, symbols)
}
/// Independent relation and expected column layout for one source.
struct Probe<'a> {
    /// File location.
    path: SourcePath<'a>,
    /// Source bytes under test.
    source: SampleText,
    /// Unknown spelling catalog.
    unknowns: &'static [UnknownName],
    /// Declared columns.
    kinds: &'static [CellKind],
    /// File relation.
    relation: Relation,
    /// All columns requested at once.
    demand: Demand,
    /// Exactly one walk observation.
    summary: Option<Reading>,
}
/// A file probe bound to deferred relation facts.
struct BoundProbe<'a, 'b, F>(&'a mut Probe<'b>, &'a mut F);
impl<'b> NumberedConsumerServicePort for Probe<'b> {
    type Session<'a, F: FileFactsServicePort + 'a>
        = BoundProbe<'a, 'b, F>
    where
        Self: 'a;
}
impl<'a, 'b, F> From<(&'a mut Probe<'b>, &'a mut F)> for BoundProbe<'a, 'b, F> {
    fn from((probe, facts): (&'a mut Probe<'b>, &'a mut F)) -> Self {
        Self(probe, facts)
    }
}
impl<F: FileFactsServicePort> ConsumeServicePort for BoundProbe<'_, '_, F> {
    fn consume(self, file: NumberedFile<'_>, _symbols: &mut Symbols) {
        let Self(probe, facts) = self;
        let mut sink = ColumnSink::default();
        let words: &mut Dictionary = file.fact_words;
        let answer = F::Fill::from((facts, &mut sink)).fill(probe.relation, &probe.demand, words);
        let width = probe.kinds.len();
        assert_eq!(sink.columns.len(), width);
        let count = sink.columns.first().map_or(0, Vec::len);
        assert!(sink.columns.iter().all(|column| column.len() == count));
        let lookup = &*words;
        let decoded = super_reading::reading(
            &sink.columns,
            probe.kinds,
            lookup,
            probe.source.0.as_bytes(),
            probe.path.as_ref(),
            probe.unknowns,
        );
        assert!(
            probe.summary.is_none(),
            "duplicate visit for {:?}",
            probe.path
        );
        probe.summary = Some(Reading {
            answer,
            columns: sink.columns.len(),
            rows: super_reading::remap_nodes(decoded, &super_reading::dfs_order_map(file.tree)),
        });
    }
}
