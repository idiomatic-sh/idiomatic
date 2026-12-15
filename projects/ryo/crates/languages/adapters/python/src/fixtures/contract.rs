//! Local test-support contract types owned by the Python language provider.

use super::reading::{Cell, Expected, dfs_order_map, reading, remap_nodes};
use crate::domain::module_context::interface::ModuleContextServicePort as _;
use crate::domain::unresolved_names::interface::UnresolvedNames as _;
use crate::domain::unresolved_names::service::UnresolvedNamesService;
use crate::domain::unresolved_names::types::Unresolved;
use ryo_language::{
    ByteSlice, CatalogMembership, CellWord, Cells, Demand, FactAnswer, FileId, Instruments,
    KindBits, LanguageConnection, MeasurementCount, OutcomeName, PointName, Position, Relation,
    RelationsItem, SourcePath, TextBytes,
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

/// Assemble the production package policy for provider tests.
pub(crate) fn packages()
-> impl crate::domain::packages::interface::PackagesServicePort + Clone + Send + Sync {
    crate::domain::packages::factory::new(crate::domain::patterns::factory::new(QuietKit), QuietKit)
}

/// The vocabulary selected for a direct reference without a package name.
pub(crate) fn unnamed_requirement() -> ryo_language::Symbol {
    UnresolvedNamesService.unknown(Unresolved::UnnamedRequirement)
}

/// Assemble the production dependency policy for provider tests.
pub(crate) fn dependencies()
-> impl crate::domain::dependencies::interface::DependenciesServicePort + Clone + Send + Sync {
    requirement_ports().dependencies
}

/// Use one package policy for requirement decoding and dependency resolution.
pub(crate) fn requirement_ports() -> crate::outbound::manifest_reading::interface::RequirementPorts<
    impl crate::domain::packages::interface::PackagesServicePort + Clone + Send + Sync,
    impl crate::domain::dependencies::interface::DependenciesServicePort + Clone + Send + Sync,
> {
    let packages = packages();
    crate::outbound::manifest_reading::interface::RequirementPorts {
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

impl ryo_language::TableFill for ColumnSink {
    fn take(&mut self) -> Vec<CellWord> {
        self.takes = self.takes.saturating_add(1_usize);
        self.spare.pop().unwrap_or_default()
    }

    fn column(&mut self, cells: Vec<CellWord>) {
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
    pub(crate) column: ryo_language::ColumnNumber,
    /// DFS node number or symbol spelling from the expected table.
    pub(crate) value: &'a Cell,
}

/// Run a relation on an already linked worker with separately instrumented tree storage.
pub(crate) struct RelationProbe<I, C, D> {
    /// Storage for fixture key spellings.
    dictionaries: D,
    /// Cell encoder chosen by the test edge.
    cells: C,
    /// The worker chosen at the test edge.
    language: LanguageConnection<I>,
    /// Tree construction with its own recorder.
    trees: ryo_language::FileTreeFactory<I>,
}

impl<I: Instruments, C: Cells, D: ryo_language::Dictionaries> RelationProbe<I, C, D> {
    /// Bind worker and storage before selecting any input.
    pub(crate) fn new(
        dictionaries: D,
        language: LanguageConnection<I>,
        trees: ryo_language::FileTreeFactory<I>,
        cells: C,
    ) -> Self {
        Self {
            dictionaries,
            cells,
            language,
            trees,
        }
    }

    /// Encode the fixture key in the current visit's tree and word dictionary.
    fn demand(
        &self,
        selector: Key<'_>,
        file: FileId,
        dfs: &[u32],
        words: &mut ryo_language::Dictionary,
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
        let walk = self.language.walk();
        let relation = Item::relation();
        assert_eq!(walk.coverage(relation), ryo_language::Coverage::Answers);
        let mut reader = walk.open();
        let mut tree = ryo_language::FileTrees::empty(&self.trees);
        let mut symbols = ryo_language::Symbols::default();
        let kinds = ryo_language::Catalog::kinds(&ryo_language::CatalogService, relation);
        assert_eq!(kinds, Item::kinds());
        let width = kinds.len();
        let file_id = FileId::from(0_u32);
        let request = ryo_language::VisitRequest {
            request: ryo_language::WalkRequest {
                path: SourcePath::from(shown),
                file: file_id,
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
                let dfs = dfs_order_map(file.tree);
                let demand = if let Some(selector) = key {
                    self.demand(selector, file_id, &dfs, file.fact_words)
                } else {
                    let columns = (0..width)
                        .map(|idx| {
                            ryo_language::ColumnNumber::from(
                                u32::try_from(idx).expect("column fits"),
                            )
                        })
                        .collect();
                    Demand::Columns(ryo_language::ColumnSet(columns))
                };
                let mut sink = ColumnSink::default();
                let answer = file
                    .facts
                    .fill(relation, &demand, file.fact_words, &mut sink);
                assert_eq!(sink.columns.len(), width);
                let decoded = reading(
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
                    remap_nodes(decoded, &dfs)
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
            .expect("failed to walk");
        result.expect("no visit for")
    }
}

/// Bind both package resolution paths to the test worker.
pub(crate) fn module_context()
-> impl crate::outbound::module_context::interface::ModuleContextOutboundPort {
    let context = crate::domain::module_context::factory::new(QuietKit);
    let inventory = context.inventory();
    crate::outbound::module_context::adapters::filesystem::factory::new(
        context, inventory, QuietKit,
    )
}
