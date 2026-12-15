//! Read generated inputs and a pinned corpus with one worker per workload.
use core::fmt::Write as _;
use core::time::Duration;
use ryo_language::ProjectInputsServicePort as _;
use ryo_language::walk::interface::WalkProviderServicePort;
use ryo_language::{
    ByteSlice, Catalog, CatalogService, CellWord, ColumnNumber, ColumnSet, Coverage, Demand,
    Dictionaries, FactAnswer, FactSource, FieldRequest, FileId, Instruments, LanguageBuild,
    LanguageName, LanguageNaming, LanguageRegistration, MeasurementCount, NoteRequest,
    NumberedConsumer, NumberedFile, NumberedWalk, OutcomeName, PointName, ProjectEngine,
    RegistrationServicePort, Relation, SourcePath, SymbolTable, SymbolTableService, Symbols,
    TableFill, TypedReader, VisitRequest, WalkEngine, WalkError, WalkFactoryServicePort,
    WalkRequest, WordRequest,
};
use ryo_python::settings::Settings;

/// Item count of the smaller generated input.
const SIZE: usize = 2_500;
/// Exclusive time ratio for a fourfold increase in input size.
const GROWTH_LIMIT: u32 = 5;
/// Number of reads used to select the fastest sample.
const ROUNDS: usize = 5;
/// Cargo flag distinguishing timing from test mode.
const BENCH_FLAG: &str = "--bench";
/// Path recognized by the provider for generated input.
const GENERATED_PATH: &str = "generated.py";
/// Independently pinned set of supported non-tree relations.
const EXPECTED_RELATIONS: &[Relation] = &[
    Relation::Function,
    Relation::Annotates,
    Relation::Assigns,
    Relation::Comment,
    Relation::Decorates,
    Relation::Defines,
    Relation::Inherits,
    Relation::Parameter,
    Relation::Reference,
    Relation::Scope,
    Relation::StaticCall,
    Relation::CallArgument,
    Relation::Resolves,
    Relation::BindingEvent,
    Relation::BindingRead,
    Relation::BindingUse,
    Relation::BindingResolution,
    Relation::LookupScope,
    Relation::BindingShadow,
    Relation::ImplicitSymbol,
    Relation::QualifiedName,
    Relation::Identifier,
    Relation::ExpressionShape,
    Relation::LiteralProperties,
    Relation::FunctionTerminal,
    Relation::ExpressionType,
    Relation::InterpolatedStringLiteral,
    Relation::LanguageTarget,
    Relation::CompilerFeature,
    Relation::AnnotationEvaluation,
    Relation::ConstantKey,
    Relation::FormatParse,
    Relation::FormatField,
    Relation::BraceFormatParse,
    Relation::BraceFormatField,
    Relation::RawFormatSegment,
    Relation::RawFormatField,
    Relation::LiteralExpressionParse,
    Relation::StaticImport,
    Relation::StandardLibraryImport,
    Relation::StringLiteral,
    Relation::BytesLiteral,
    Relation::FormatSpecification,
    Relation::SyntaxError,
    Relation::EmbeddedExpression,
    Relation::SourceLocation,
    Relation::NumericLiteral,
    Relation::TokenLink,
];
/// Divan identity retained for this corpus workload.
const CORPUS_NAME: &str = "pinned_allocation_corpus";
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

/// Column sink recycling buffers across fills and counting total rows written.
#[derive(Default)]
struct BenchSink {
    /// Spare buffers reused across columns.
    spare: Vec<Vec<CellWord>>,
    /// Row count from the first column of this fill.
    last_rows: usize,
    /// First cell captured from column 0 (for keyed-fill probing).
    first_cell: Option<CellWord>,
    /// Whether column 0 has been observed since the last reset.
    saw_first_col: bool,
}

impl BenchSink {
    /// Resets per-fill counters while keeping pooled column capacities.
    fn reset(&mut self) {
        self.last_rows = 0_usize;
        self.first_cell = None;
        self.saw_first_col = false;
    }
}

impl TableFill for BenchSink {
    fn take(&mut self) -> Vec<CellWord> {
        self.spare.pop().unwrap_or_default()
    }

    fn column(&mut self, mut cells: Vec<CellWord>) {
        if !self.saw_first_col {
            self.saw_first_col = true;
            self.last_rows = cells.len();
            self.first_cell = cells.first().copied();
        }
        let _observed = core::hint::black_box(&cells);
        cells.clear();
        self.spare.push(cells);
    }
}

/// One consumer per workload, with a concrete fact source borrowed for each file.
struct BenchVisit {
    /// Full-column requests prepared before timing.
    demands: Vec<(Relation, Demand)>,
    /// Follow the full Function fill with a lookup of its first key.
    probe_function: bool,
    /// Column buffers reused across fills.
    sink: BenchSink,
}

impl NumberedConsumer for BenchVisit {
    fn consume<'file, F>(&mut self, file: NumberedFile<'file, F>, _symbols: &mut Symbols)
    where
        F: FactSource + ?Sized + 'file,
    {
        let mut total_rows = 0_usize;
        for (relation, demand) in &self.demands {
            self.sink.reset();
            let answer = file
                .facts
                .fill(*relation, demand, file.fact_words, &mut self.sink);
            assert!(
                matches!(answer, FactAnswer::Answered(_)),
                "benchmark fill did not answer {relation:?}: {answer:?}"
            );
            total_rows = total_rows.saturating_add(self.sink.last_rows);
            if self.probe_function && *relation == Relation::Function {
                assert!(
                    self.sink.first_cell.is_some(),
                    "generated Function rows must supply a key"
                );
                let Some(key) = self.sink.first_cell else {
                    continue;
                };
                let lookup = Demand::Key {
                    column: ColumnNumber::from(0_u32),
                    key,
                };
                self.sink.reset();
                let keyed = file
                    .facts
                    .fill(*relation, &lookup, file.fact_words, &mut self.sink);
                assert!(
                    matches!(keyed, FactAnswer::Answered(_)),
                    "keyed Function fill must answer: {keyed:?}"
                );
                total_rows = total_rows.saturating_add(self.sink.last_rows);
            }
        }
        assert!(
            total_rows > 0_usize,
            "benchmark walk must produce non-zero rows"
        );
        let _kept = core::hint::black_box(total_rows);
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
    for ((relation, _), expected) in reads.iter().zip(EXPECTED_RELATIONS) {
        assert_eq!(relation, expected, "benchmark relation order changed");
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
                fields: FieldRequest::Unwanted,
            },
            naming: LanguageNaming::Detected,
            notes: NoteRequest::Unwanted,
            words: WordRequest::Unwanted,
        };
        // The typed reader resets tree columns, scratch and dictionaries on reuse.
        // Word collection is disabled and the consumer leaves the symbol arena untouched.
        self.reader
            .visit(visit, &mut self.symbols, &mut self.consumer)
    }

    fn timed(&mut self, text: &str) -> Duration {
        core::iter::repeat_with(|| {
            let sample = ryo_replay::sample(|| self.read(GENERATED_PATH, text));
            assert_eq!(sample.output, Ok(()), "generated input must be readable");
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
    /// Fill Function, look up its first key and then fill Reference.
    Keyed(divan::Bencher<'a, 'b>, String),
    /// Time the supplied sources with Divan.
    Replay(divan::Bencher<'a, 'b>, Vec<(String, String)>),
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

impl<'a, 'b, S, T: ryo_language::FileTrees> LanguageRegistration<QuietKit>
    for BenchRegistration<'a, 'b, S, T>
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

impl<F, D, S, T: ryo_language::FileTrees> RegistrationServicePort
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
        let mut reads = demands(&inputs.catalog, &walk);
        let probe_function = matches!(inputs.workload, Workload::Keyed(..));
        if probe_function {
            reads.retain(|(relation, _)| {
                matches!(relation, Relation::Function | Relation::Reference)
            });
        }
        let consumer = BenchVisit {
            demands: reads,
            probe_function,
            sink: inputs.sink,
        };
        let mut worker = BenchmarkService::new(walk.open_typed(), inputs.symbols, consumer);
        match inputs.workload {
            Workload::Growth => {
                let small = worker.timed(&generated(SIZE));
                // Open a reader with fresh file storage for each growth size.
                worker.reader = walk.open_typed();
                worker.symbols = Symbols::default();
                worker.consumer.sink = BenchSink::default();
                let large = worker.timed(&generated(4 * SIZE));
                assert!(
                    large < small * GROWTH_LIMIT,
                    "fourfold input grew from {small:?} to {large:?}"
                );
            }
            Workload::Keyed(bencher, text) => {
                bencher.bench_local(|| {
                    assert_eq!(worker.read(GENERATED_PATH, &text), Ok(()), "keyed walk");
                });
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
    let dictionaries = ryo_language::testing::dictionaries::factory::new(kit);
    let trees = ryo_language::testing::trees::factory::new(kit);
    let words = dictionaries.clone();
    let lookup = ryo_language::FileTrees::lookup(&trees).clone();
    let project = kit;
    let dependencies = ryo_language::factory::new(ryo_language::WalkSelection {
        instruments: kit,
        project: move || ryo_language::ProjectDependencies {
            files: ryo_language::factory::new(project).files(),
            context: ryo_language::factory::new(project).context(),
        },
        worker: move |observer| ryo_language::TextRoles {
            dictionaries: words.clone(),
            lookup: lookup.clone(),
            cells: ryo_language::CellsService,
            source: (),
            diagnostics: ryo_language::DiagnosticRowsService::new(observer, words.clone()),
            relations: Settings::default(),
        },
    })
    .registration();
    let mut registrar = BenchRegistration(
        Some(BenchInputs {
            workload,
            catalog: CatalogService,

            symbols: Symbols::default(),
            sink: BenchSink::default(),
        }),
        SymbolTableService,
        trees,
    );
    let linked = ryo_python::factory::new(kit, dependencies, dictionaries, &mut registrar);
    assert!(
        matches!(linked, Ok(Some(()))),
        "register workload once: {linked:?}"
    );
    assert!(registrar.0.is_none(), "provider must register the workload");
}

/// Generate a Python module with one typed parameter, format string and comment per function.
fn generated(count: usize) -> String {
    let mut text = String::from("from typing import Any\n\n");
    for each in 0..count {
        let written = write!(
            text,
            "# f_{each} greets.\ndef f_{each}(name: str) -> str:\n    return f\"hello, {{name}}\"\n\n"
        );
        assert_eq!(written, Ok(()), "writing generated Python cannot fail");
    }
    assert!(!text.is_empty(), "generated workload must contain source");
    text
}

/// Compare the two generated sizes on one worker.
fn complexity() {
    link_provider(Workload::Growth);
}

/// Read all supported relations at both generated sizes.
#[divan::bench(args = [SIZE, 4 * SIZE])]
fn generated_every_relation(bencher: divan::Bencher<'_, '_>, count: usize) {
    let inputs = vec![(GENERATED_PATH.to_owned(), generated(count))];
    link_provider(Workload::Replay(bencher, inputs));
}

/// Time a whole and keyed Function fill followed by a whole Reference fill.
#[divan::bench(args = [2_000_usize, 8_000_usize])]
fn fillers_whole_and_by_key(bencher: divan::Bencher<'_, '_>, functions: usize) {
    link_provider(Workload::Keyed(bencher, generated(functions)));
}

/// Load only the published Python allocation sample before timing.
fn pinned_inputs() -> std::io::Result<Vec<(String, String)>> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/allocation");
    let path = "bindings.py";
    let contents = std::fs::read_to_string(root.join(path))?;
    Ok(vec![(path.to_owned(), contents)])
}

/// Read every pinned sample with one worker.
#[divan::bench(name = CORPUS_NAME)]
fn corpus_replay(bencher: divan::Bencher<'_, '_>) {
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
    divan::Divan::default()
        .max_time(Duration::from_secs(10))
        .config_with_args()
        .main();
}
