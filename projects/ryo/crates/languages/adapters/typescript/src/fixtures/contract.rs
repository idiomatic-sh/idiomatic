//! Local test-support contract types owned by the TypeScript language provider.

pub(crate) use super::reading::{
    AnnotatesExpectedRow, AssignsExpectedRow, BindingReadExpectedRow, BindingUseExpectedRow,
    CallArgumentExpectedRow, CommentExpectedRow, CompilerFeatureExpectedRow, DecoratesExpectedRow,
    DefinesExpectedRow, DirectiveExpectedRow, Expected, ExpressionShapeExpectedRow,
    FlowBlockExpectedRow, FlowEdgeExpectedRow, FlowMemberExpectedRow, FlowStepExpectedRow,
    FunctionExpectedRow, InheritsExpectedRow, NumericLiteralExpectedRow, ParameterExpectedRow,
    PatternChildExpectedRow, PatternParseExpectedRow, PatternSyntaxExpectedRow,
    ReferenceExpectedRow, ResolvesExpectedRow, ScopeExpectedRow, SemanticChildExpectedRow,
    SemanticSyntaxExpectedRow, SourceLocationExpectedRow, StaticCallExpectedRow,
    StaticImportExpectedRow, StringLiteralExpectedRow, SyntaxChildExpectedRow,
    SyntaxErrorExpectedRow, SyntaxTreeExpectedRow, VisibilityExpectedRow, expected_rows, file,
    name, node, number, span, unknown,
};
use super::reading::{Cell, dfs_order_map, reading, remap_nodes};
use ryo_language::{
    ByteSlice, Catalog as _, CatalogService, CellWord, ColumnNumber, ColumnSet, Demand, Dictionary,
    FactAnswer, FieldRequest, FileId, Instruments, KindBits, LanguageNaming, MeasurementCount,
    NoteRequest, OutcomeName, PointName, RelationsItem, SourcePath, Symbols, TableFill,
    VisitRequest, WalkError, WalkRequest, WordRequest,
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
    fn take(&mut self) -> Vec<CellWord> {
        self.spare.pop().unwrap_or_default()
    }

    fn column(&mut self, cells: Vec<CellWord>) {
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
pub(crate) struct RelationProbe<I> {
    /// The worker chosen at the test edge.
    language: ryo_language::LanguageConnection<I>,
    /// Tree construction with its own recorder.
    trees: ryo_language::FileTreeFactory<I>,
}

impl<I: Instruments> RelationProbe<I> {
    /// Bind worker and storage before selecting any input.
    pub(crate) fn new(
        language: ryo_language::LanguageConnection<I>,
        trees: ryo_language::FileTreeFactory<I>,
    ) -> Self {
        Self { language, trees }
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
        ryo_language::CatalogMembership: From<[R; 0]>,
    {
        let walk = self.language.walk();
        assert_eq!(
            walk.coverage(R::relation()),
            ryo_language::Coverage::Answers
        );
        let mut reader = walk.open();
        let mut tree = ryo_language::FileTrees::empty(&self.trees);
        let mut symbols = Symbols::default();
        let relation = R::relation();
        let kinds = CatalogService.kinds(relation);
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
            },
            naming: LanguageNaming::Detected,
            notes: NoteRequest::Unwanted,
            words: WordRequest::Wanted,
        };
        let mut summary = None;
        reader.visit(request, &mut tree, &mut symbols, &mut |file, _symbols| {
            let mut sink = ColumnSink::default();
            let words: &mut Dictionary<I> = file.fact_words;
            let answer = file.facts.fill(relation, &demand, words, &mut sink);
            assert_eq!(width, R::columns().len());
            assert_eq!(sink.columns.len(), width);
            let count = sink.columns.first().map_or(0, Vec::len);
            assert!(sink.columns.iter().all(|column| column.len() == count));
            let lookup = ryo_language::share(words);
            let decoded = reading(
                &sink.columns,
                kinds,
                &lookup,
                source.0.as_bytes(),
                path.as_ref(),
                walk.unknown_reasons(),
            );
            assert!(summary.is_none(), "duplicate visit for {path:?}");
            summary = Some(Reading {
                answer,
                columns: sink.columns.len(),
                rows: remap_nodes(decoded, &dfs_order_map(file.tree)),
            });
        })?;
        Ok(summary.expect("the walk must visit the file"))
    }
}
