//! Local test-support contract types owned by the Python language provider.

use super::reading::{Cell, decode_columns, dfs_order_map, remap_nodes};
use ryo_language::{
    ByteSlice, CatalogMembership, FactAnswer, Instruments, KindBits, LanguageConnection,
    MeasurementCount, OutcomeName, PointName, Relation, RelationsItem, SourcePath,
};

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

/// Placeholder for expected rows in local fixture wiring.
#[derive(Clone, Debug, Default)]
pub(crate) struct Expected;

/// Placeholder for expected manifest rows in local fixture wiring.
#[derive(Clone, Debug, Default)]
pub(crate) struct ManifestExpected;

/// Placeholder for unfilled column reasons in local fixture wiring.
#[derive(Clone, Debug, Default)]
pub(crate) struct Unfilled;

/// Configured Python connection produced by fixture target selection.
pub(crate) struct ConfiguredFixture<I> {
    /// Linked Python language connection under the selected parser settings.
    pub(crate) language: LanguageConnection<I>,
}

/// Outcome of inspecting a fixture source for `# parse_options`.
pub(crate) enum SelectedFixture<I> {
    /// No target-version option was declared; retain the caller's default.
    Inherit,
    /// Explicit target-version option was declared and linked.
    Configured(ConfiguredFixture<I>),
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
    pub(crate) columns: Vec<Vec<ryo_language::CellWord>>,
    /// Recycled spare buffers handed back to `take` on subsequent fills.
    pub(crate) spare: Vec<Vec<ryo_language::CellWord>>,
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

impl ryo_language::TableFill for ColumnSink {
    fn take(&mut self) -> Vec<ryo_language::CellWord> {
        self.takes = self.takes.saturating_add(1_usize);
        self.spare.pop().unwrap_or_default()
    }

    fn column(&mut self, cells: Vec<ryo_language::CellWord>) {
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

/// Run a relation on an already linked worker with separately instrumented tree storage.
pub(crate) struct RelationProbe<I> {
    /// The worker chosen at the test edge.
    language: LanguageConnection<I>,
    /// Tree construction with its own recorder.
    trees: ryo_language::FileTreeFactory<I>,
}

impl<I: Instruments> RelationProbe<I> {
    /// Bind worker and storage before selecting any input.
    pub(crate) fn new(
        language: LanguageConnection<I>,
        trees: ryo_language::FileTreeFactory<I>,
    ) -> Self {
        Self { language, trees }
    }

    /// Request every column of the catalog relation through the production worker.
    pub(crate) fn reading<Item>(&self, shown: &str, source: &str) -> Reading
    where
        Item: RelationsItem,
        CatalogMembership: From<[Item; 0]>,
    {
        let walk = self.language.walk();
        let relation = Item::relation();
        assert_eq!(walk.coverage(relation), ryo_language::Coverage::Answers);
        let mut reader = walk.open();
        let mut tree = ryo_language::FileTrees::empty(&self.trees);
        let mut symbols = ryo_language::Symbols::default();
        let kinds = ryo_language::Catalog::kinds(&ryo_language::CatalogService, relation);
        assert_eq!(kinds, Item::kinds());
        let width = kinds.len();
        let cols: Box<[ryo_language::ColumnNumber]> = (0..width)
            .map(|idx| ryo_language::ColumnNumber::from(u32::try_from(idx).unwrap_or(u32::MAX)))
            .collect();
        let demand = ryo_language::Demand::Columns(ryo_language::ColumnSet(cols));
        let request = ryo_language::VisitRequest {
            request: ryo_language::WalkRequest {
                path: SourcePath::from(shown),
                file: ryo_language::FileId::from(0_u32),
                source: ByteSlice::from(source.as_bytes()),
                fields: ryo_language::FieldRequest::Wanted,
            },
            naming: ryo_language::LanguageNaming::Detected,
            notes: ryo_language::NoteRequest::Unwanted,
            words: ryo_language::WordRequest::Wanted,
        };
        let mut result = None;
        reader
            .visit(request, &mut tree, &mut symbols, &mut |file, _symbols| {
                let mut sink = ColumnSink::default();
                let answer = file
                    .facts
                    .fill(relation, &demand, file.fact_words, &mut sink);
                assert_eq!(sink.columns.len(), width);
                let decoded = decode_columns(
                    &sink.columns,
                    kinds,
                    &ryo_language::share(file.fact_words),
                    source.as_bytes(),
                    shown,
                    walk.unknown_reasons(),
                );
                // Annotation evaluation uses table positions. Other fixtures use DFS numbering.
                let rows = if relation == Relation::AnnotationEvaluation {
                    decoded
                } else {
                    remap_nodes(decoded, &dfs_order_map(file.tree))
                };
                assert!(
                    result
                        .replace(Reading {
                            relation,
                            answer,
                            rows
                        })
                        .is_none(),
                    "duplicate visit for {shown}"
                );
            })
            .unwrap_or_else(|error| panic!("failed to walk {shown}: {error:?}"));
        result.unwrap_or_else(|| panic!("no visit for {shown}"))
    }
}
