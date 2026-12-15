//! Read generated inputs and a pinned corpus with one worker per workload.
use core::time::Duration;
use divan::Bencher;
use ryo_language::walk::interface::WalkProviderServicePort;
use ryo_language::{
    ByteSlice, Catalog, CatalogService, CellWord, CellsService, ColumnNumber, ColumnSet, Coverage,
    Demand, DiagnosticRowsService, Dictionaries, FactAnswer, FactSource, FieldRequest, FileId,
    FileTrees, FlowRoles, Instruments, KeysService, LanguageBuild, LanguageName, LanguageNaming,
    LanguageRegistration, LosslessTreesService, MeasurementCount, NoteRequest, NumberedConsumer,
    NumberedFile, NumberedWalk, OutcomeName, PointName, ProjectDependencies, ProjectEngine,
    ProjectInputsServicePort as _, RegistrationServicePort, Relation, SourcePath,
    SourceTextService, SymbolTable, SymbolTableService, Symbols, TableFill, TextRoles, TypedReader,
    VisitRequest, WalkEngine, WalkError, WalkFactoryServicePort, WalkRequest, WalkSelection,
    WordRequest,
};
use std::fmt::Write as _;
use std::io::Result as IoResult;
use std::path::Path;

/// Item count of the smaller generated input.
const SIZE: usize = 2_500;
/// Maximum time ratio for a fourfold increase in input size.
const GROWTH_LIMIT: u32 = 5;
/// Number of reads used to select the fastest sample.
const ROUNDS: usize = 5;
/// Cargo flag distinguishing timing from test mode.
const BENCH_FLAG: &str = "--bench";
/// Path recognized by the provider for generated input.
const GENERATED_PATH: &str = "generated.ts";
/// Independently pinned set of supported non-tree relations.
const EXPECTED_RELATIONS: &[Relation] = &[
    Relation::Annotates,
    Relation::Assigns,
    Relation::BindingRead,
    Relation::BindingUse,
    Relation::CallArgument,
    Relation::Comment,
    Relation::CompilerFeature,
    Relation::Decorates,
    Relation::Defines,
    Relation::Directive,
    Relation::ExpressionShape,
    Relation::FlowBlock,
    Relation::FlowEdge,
    Relation::FlowMember,
    Relation::FlowStep,
    Relation::Function,
    Relation::Inherits,
    Relation::NumericLiteral,
    Relation::Parameter,
    Relation::PatternChild,
    Relation::PatternParse,
    Relation::PatternSyntax,
    Relation::Reference,
    Relation::Resolves,
    Relation::Scope,
    Relation::SourceLocation,
    Relation::StaticCall,
    Relation::StaticImport,
    Relation::StringLiteral,
    Relation::SyntaxError,
    Relation::Visibility,
];
/// Divan identity retained for this corpus workload.
const CORPUS_NAME: &str = "pinned_corpus_every_relation";
/// Names of pinned samples that must be empty.
const EMPTY_SAMPLES: &[&str] = &[];

/// Record no instrumentation events while timing.
#[derive(Clone, Copy)]
struct QuietKit;

impl Instruments for QuietKit {
    type Start = ();
    fn enter(&self, _point: PointName) {}
    fn leave(&self, (): Self::Start, _counts: &[MeasurementCount]) {}
    fn outcome(&self, _point: PointName, _outcome: OutcomeName) {}
}

/// Observe every column and return its cleared allocation to the pool.
#[derive(Default)]
struct BenchSink {
    /// Reusable column storage.
    spare: Vec<Vec<CellWord>>,
    /// Row count of the first emitted column for the current demand.
    first: Option<usize>,
    /// Sum of relation rows in this file.
    rows: usize,
}

impl TableFill for BenchSink {
    fn take(&mut self) -> Vec<CellWord> {
        self.spare.pop().unwrap_or_default()
    }

    fn column(&mut self, mut cells: Vec<CellWord>) {
        let _first = self.first.get_or_insert(cells.len());
        cells.clear();
        self.spare.push(cells);
    }
}

/// One consumer per workload, with a concrete fact source borrowed for each file.
struct BenchVisit {
    /// Full-column requests prepared before timing.
    demands: Vec<(Relation, Demand)>,
    /// Column buffers reused across fills.
    sink: BenchSink,
}

impl NumberedConsumer for BenchVisit {
    fn consume<'file, F>(&mut self, file: NumberedFile<'file, F>, _symbols: &mut Symbols)
    where
        F: FactSource + ?Sized + 'file,
    {
        for (relation, demand) in &self.demands {
            self.sink.first = None;
            let answer = file
                .facts
                .fill(*relation, demand, file.fact_words, &mut self.sink);
            assert!(
                matches!(answer, FactAnswer::Answered(_)),
                "expected rows for {relation:?}: {answer:?}"
            );
            self.sink.rows = self
                .sink
                .rows
                .saturating_add(self.sink.first.unwrap_or_default());
        }
        let _rows = std::hint::black_box(self.sink.rows);
    }
}

/// Ask for every column of every supported relation supplied by the provider.
fn demands(catalog: &impl Catalog, walk: &impl WalkEngine) -> Vec<(Relation, Demand)> {
    let reads: Vec<_> = catalog
        .all()
        .iter()
        .copied()
        .filter(|relation| {
            walk.coverage(*relation) == Coverage::Answers
                && !matches!(
                    relation,
                    Relation::SyntaxTree
                        | Relation::SyntaxChild
                        | Relation::SemanticSyntax
                        | Relation::SemanticChild
                )
        })
        .map(|relation| {
            let columns = (0..catalog.kinds(relation).len())
                .map(|index| ColumnNumber::from(u32::try_from(index).unwrap_or(u32::MAX)))
                .collect();
            (relation, Demand::Columns(ColumnSet(columns)))
        })
        .collect();
    assert!(!reads.is_empty(), "benchmark requires relation reads");
    assert_eq!(
        reads.len(),
        EXPECTED_RELATIONS.len(),
        "relation count changed"
    );
    for (relation, _) in &reads {
        assert!(
            EXPECTED_RELATIONS.contains(relation),
            "unexpected relation {relation:?}"
        );
    }
    reads
}

/// Read files and measure growth on one bound worker.
trait BenchmarkServicePort {
    /// Read a file and request the selected facts.
    fn read(&mut self, path: &str, text: &str) -> Result<(), WalkError>;
    /// Return the fastest generated read.
    fn timed(&mut self, text: &str) -> Duration;
}

/// Typed worker and reusable state for one workload.
struct BenchmarkService<R> {
    /// Reader opened before timing.
    reader: R,

    /// Per-worker symbol storage.
    symbols: Symbols,
    /// Demands and column storage for the workload.
    consumer: BenchVisit,
}

impl<R> BenchmarkService<R>
where
    R: TypedReader,
{
    /// Bind one worker to its reusable buffers.
    fn new(reader: R, symbols: Symbols, consumer: BenchVisit) -> Self {
        Self {
            reader,
            symbols,
            consumer,
        }
    }
}

impl<R> BenchmarkServicePort for BenchmarkService<R>
where
    R: TypedReader,
{
    fn read(&mut self, path: &str, text: &str) -> Result<(), WalkError> {
        let visit = VisitRequest {
            request: WalkRequest {
                path: SourcePath::from(path),
                file: FileId::from(0_u32),
                source: ByteSlice::from(text.as_bytes()),
                fields: FieldRequest::Wanted,
            },
            naming: LanguageNaming::Detected,
            notes: NoteRequest::Unwanted,
            words: WordRequest::Unwanted,
        };
        // The typed reader resets tree columns, scratch and dictionaries on reuse.
        // Word collection is disabled and the consumer leaves the symbol arena untouched.
        self.consumer.sink.rows = 0;
        self.reader
            .visit(visit, &mut self.symbols, &mut self.consumer)
    }

    fn timed(&mut self, text: &str) -> Duration {
        core::iter::repeat_with(|| {
            let sample = ryo_replay::sample(|| self.read("growth.ts", text));
            assert_eq!(sample.output, Ok(()), "generated input must be readable");
            assert!(self.consumer.sink.rows > 0, "growth check must emit rows");
            sample.elapsed.wall
        })
        .take(ROUNDS)
        .min()
        .unwrap_or_default()
    }
}

/// Measurements selected by the benchmark entry points.
enum Workload<'a, 'b> {
    /// Check scaling on generated sources.
    Growth,
    /// Time the supplied sources with Divan.
    Replay(Bencher<'a, 'b>, Vec<(String, String)>),
}

/// The benchmark edge selects the catalog and allocates the buffers once.
struct BenchInputs<'a, 'b> {
    /// Work selected before registration.
    workload: Workload<'a, 'b>,
    /// Catalog used to prepare demands.
    catalog: CatalogService,

    /// Per-worker symbol storage.
    symbols: Symbols,
    /// Column buffers reused across fills.
    sink: BenchSink,
}

/// Bind the selected symbol policy and consume the workload exactly once.
struct BenchRegistration<'a, 'b, S, T>(Option<BenchInputs<'a, 'b>>, S, T);
/// The workload and the concrete numbered walk supplied by the provider.
struct PendingBench<'a, 'b, W>(Option<BenchInputs<'a, 'b>>, W);

impl<'a, 'b, S, T: FileTrees> LanguageRegistration<QuietKit> for BenchRegistration<'a, 'b, S, T>
where
    S: SymbolTable + Clone + Send + Sync + 'static,
{
    type Trees = T;
    fn trees(&self) -> &T {
        &self.2
    }
    type Table = S;

    fn symbol_table(&self) -> Self::Table {
        self.1.clone()
    }

    type Registered = Option<()>;
    type Pending<'r, F, P, D>
        = PendingBench<'a, 'b, NumberedWalk<F, QuietKit, D, S, T>>
    where
        Self: 'r,
        F: WalkFactoryServicePort<Worker: WalkProviderServicePort<Instruments = QuietKit>>,
        D: Dictionaries<Instruments = QuietKit>,
        P: ProjectEngine + 'static;
}

/// Inputs supplied by the language registration contract.
type RegistrationInputs<'r, 'a, 'b, W, P, S, T> = (
    &'r mut BenchRegistration<'a, 'b, S, T>,
    LanguageName,
    LanguageBuild,
    W,
    P,
);

impl<'a, 'b, W, P, S, T> From<RegistrationInputs<'_, 'a, 'b, W, P, S, T>>
    for PendingBench<'a, 'b, W>
{
    fn from((registrar, _, _, walk, _): RegistrationInputs<'_, 'a, 'b, W, P, S, T>) -> Self {
        Self(registrar.0.take(), walk)
    }
}

impl<F, D, S, T: FileTrees> RegistrationServicePort
    for PendingBench<'_, '_, NumberedWalk<F, QuietKit, D, S, T>>
where
    F: WalkFactoryServicePort<Worker: WalkProviderServicePort<Instruments = QuietKit>>,
    D: Dictionaries<Instruments = QuietKit>,
    S: SymbolTable + Send + Sync + 'static,
{
    type Registered = Option<()>;

    fn register(self) -> Self::Registered {
        let Self(pending, walk) = self;
        let inputs = pending?;
        let consumer = BenchVisit {
            demands: demands(&inputs.catalog, &walk),
            sink: inputs.sink,
        };
        let mut worker = BenchmarkService::new(walk.open_typed(), inputs.symbols, consumer);
        match inputs.workload {
            Workload::Growth => {
                let small = worker.timed(&generated(SIZE));
                let large = worker.timed(&generated(4 * SIZE));
                let limit = small.saturating_mul(GROWTH_LIMIT);
                assert!(
                    large <= limit,
                    "fourfold input grew from {small:?} to {large:?}, limit {limit:?}"
                );
            }
            Workload::Replay(bencher, inputs) => {
                bencher.bench_local(|| {
                    for (path, text) in &inputs {
                        assert_eq!(worker.read(path, text), Ok(()), "reading {path}");
                    }
                });
            }
        }
        Some(())
    }
}

/// Choose the worker dependencies and run one workload.
fn link_provider(workload: Workload<'_, '_>) {
    let kit = QuietKit;
    let dependencies = || ProjectDependencies {
        files: ryo_language::factory::new(kit).files(),
        context: ryo_language::factory::new(kit).context(),
    };
    let dictionaries = ryo_language::testing::dictionaries::factory::new(kit);
    let mut registrar = BenchRegistration(
        Some(BenchInputs {
            workload,
            catalog: CatalogService,

            symbols: Symbols::default(),
            sink: BenchSink::default(),
        }),
        SymbolTableService,
        ryo_language::testing::trees::factory::new(kit),
    );
    let words = dictionaries.clone();
    let lookup = FileTrees::lookup(&registrar.2).clone();
    let selected = ryo_language::factory::new(WalkSelection {
        instruments: QuietKit,
        project: dependencies,
        worker: move |observer: QuietKit| TextRoles {
            dictionaries: words.clone(),
            lookup: lookup.clone(),
            cells: CellsService,
            source: SourceTextService::owned(observer),
            diagnostics: DiagnosticRowsService::new(observer, words.clone()),
            relations: FlowRoles {
                keys: KeysService,
                flow_source: LosslessTreesService,
                decoded: ryo_language::factory::new(observer).decoded(),
            },
        },
    })
    .registration();
    let linked = ryo_typescript::factory::new(kit, selected, dictionaries, &mut registrar);
    assert!(
        matches!(linked, Ok(Some(()))),
        "register workload once: {linked:?}"
    );
    assert!(registrar.0.is_none(), "provider must register the workload");
}

/// Build a representative source with the requested number of items.
fn generated(count: usize) -> String {
    let mut text = String::from("'use strict';\n");
    for idx in 0..count {
        let prev = idx.saturating_sub(1);
        let written = write!(
            text,
            "// item {idx}\nimport {{ helper_{idx} }} from './mod_{idx}';\nexport interface Spec_{idx} {{ value: number; }}\nexport class Box_{idx} implements Spec_{idx} {{ public value: number = {idx}; }}\nexport function run_{idx}(arg: Box_{idx}): number {{\n  let total: number = arg.value + {idx};\n  total = total + 1;\n  const label: string = \"label_{idx}\";\n  if (total > {prev}) {{ return helper_{idx}(total, label); }}\n  return total;\n}}\n",
        );
        assert_eq!(written, Ok(()), "writing generated TypeScript cannot fail");
    }
    text
}

/// Compare the two generated sizes on one worker.
fn complexity() {
    link_provider(Workload::Growth);
}

/// Read all supported relations at both generated sizes.
#[divan::bench(args = [SIZE, 4 * SIZE])]
fn generated_every_relation(bencher: Bencher<'_, '_>, count: usize) {
    let inputs = vec![(GENERATED_PATH.to_owned(), generated(count))];
    link_provider(Workload::Replay(bencher, inputs));
}

/// Load the pinned samples outside the timing loop.
fn pinned_inputs() -> IoResult<Vec<(String, String)>> {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let fixture_paths = [
        (
            "TSAsExpression.ts",
            manifest_dir.join("tests/fixtures/corpus/TSAsExpression.ts"),
        ),
        (
            "TSConditionalType.ts",
            manifest_dir.join("tests/fixtures/corpus/TSConditionalType.ts"),
        ),
        (
            "TSNonNullExpression.ts",
            manifest_dir.join("tests/fixtures/corpus/TSNonNullExpression.ts"),
        ),
        (
            "TSTupleType.ts",
            manifest_dir.join("tests/fixtures/corpus/TSTupleType.ts"),
        ),
        (
            "types.ts",
            manifest_dir.join("tests/fixtures/allocation/types.ts"),
        ),
    ];
    fixture_paths
        .into_iter()
        .map(|(name, path)| Ok((name.to_owned(), std::fs::read_to_string(path)?)))
        .collect()
}

/// Time the same pinned sources, in order, through a single worker.
#[divan::bench(name = CORPUS_NAME)]
fn corpus_replay(bencher: Bencher<'_, '_>) {
    let loaded = pinned_inputs();
    assert!(
        loaded.is_ok(),
        "read pinned samples: {:?}",
        loaded.as_ref().err()
    );
    let Ok(inputs) = loaded else { return };
    assert!(
        inputs.iter().any(|(_, text)| !text.is_empty()),
        "supply at least one nonempty pinned allocation sample"
    );
    for (path, text) in &inputs {
        assert_eq!(
            text.is_empty(),
            EMPTY_SAMPLES.contains(&path.as_str()),
            "unexpected sample size for {path}"
        );
    }
    for path in EMPTY_SAMPLES {
        assert!(
            inputs.iter().any(|(name, _)| name == path),
            "missing empty sample {path}"
        );
    }
    link_provider(Workload::Replay(bencher, inputs));
}

/// Run the scaling check only when Divan is timing workloads.
fn main() {
    if std::env::args().any(|argument| argument == BENCH_FLAG) {
        complexity();
    }
    divan::main();
}
