//! Read generated inputs and a pinned corpus with one worker per workload.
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

/// Item count of the smaller generated input.
const SIZE: usize = 2_500;
/// Exclusive time ratio for a fourfold increase in input size.
const GROWTH_LIMIT: u32 = 5;
/// Number of reads used to select the fastest sample.
const ROUNDS: usize = 5;
/// Cargo flag distinguishing timing from test mode.
const BENCH_FLAG: &str = "--bench";
/// Path recognized by the provider for generated input.
const GENERATED_PATH: &str = "generated.go";
/// Independently pinned set of supported non-tree relations.
const EXPECTED_RELATIONS: &[Relation] = &[
    Relation::Annotates,
    Relation::Assigns,
    Relation::CallArgument,
    Relation::Comment,
    Relation::Defines,
    Relation::Directive,
    Relation::Entry,
    Relation::Function,
    Relation::Inherits,
    Relation::Mapping,
    Relation::Parameter,
    Relation::Reference,
    Relation::Resolves,
    Relation::Scope,
    Relation::SourceLocation,
    Relation::StaticCall,
    Relation::StaticImport,
    Relation::StringLiteral,
    Relation::SyntaxError,
];
/// Divan identity retained for this corpus workload.
const CORPUS_NAME: &str = "corpus_every_relation";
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

/// Reusable columnar sink for benchmark fills.
#[derive(Debug, Default)]
struct BenchSink {
    /// Emitted columns for the current fill.
    columns: Vec<Vec<CellWord>>,
    /// Recycled buffers for subsequent fills.
    pool: Vec<Vec<CellWord>>,
}

impl BenchSink {
    /// Clears emitted columns while retaining allocations in the pool.
    fn recycle(&mut self) {
        for mut col in self.columns.drain(..) {
            col.clear();
            self.pool.push(col);
        }
    }
}

impl TableFill for BenchSink {
    fn take(&mut self) -> Vec<CellWord> {
        self.pool.pop().unwrap_or_default()
    }

    fn column(&mut self, cells: Vec<CellWord>) {
        self.columns.push(cells);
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
        let mut rows_total = 0_usize;
        for (relation, demand) in &self.demands {
            self.sink.recycle();
            let answer = file
                .facts
                .fill(*relation, demand, file.fact_words, &mut self.sink);
            assert!(
                !matches!(answer, FactAnswer::Refused(_)),
                "benchmark fill unexpectedly refused {relation:?}: {answer:?}"
            );
            rows_total += self.sink.columns.first().map_or(0, Vec::len);
        }
        let _rows = core::hint::black_box(rows_total);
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
    Growth(usize, &'a mut Duration),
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
        let consumer = BenchVisit {
            demands: demands(&inputs.catalog, &walk),
            sink: inputs.sink,
        };
        let mut worker = BenchmarkService::new(walk.open_typed(), inputs.symbols, consumer);
        match inputs.workload {
            Workload::Growth(count, elapsed) => {
                *elapsed = worker.timed(&generated(count));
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
    let dependencies = || ryo_language::ProjectDependencies {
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
    let lookup = ryo_language::FileTrees::lookup(&registrar.2).clone();
    let selected = ryo_language::factory::new(ryo_language::WalkSelection {
        instruments: QuietKit,
        project: dependencies,
        worker: move |observer: QuietKit| ryo_language::TextRoles {
            dictionaries: words.clone(),
            lookup: lookup.clone(),
            cells: ryo_language::CellsService,
            source: ryo_language::SourceTextService::owned(observer),
            diagnostics: ryo_language::DiagnosticRowsService::new(observer, words.clone()),
            relations: ryo_language::TermsService,
        },
    })
    .registration();
    let linked = ryo_go::factory::new(kit, selected, dictionaries, &mut registrar);
    assert!(
        matches!(linked, Ok(Some(()))),
        "register workload once: {linked:?}"
    );
    assert!(registrar.0.is_none(), "provider must register the workload");
}

/// Build a representative source with the requested number of items.
fn generated(count: usize) -> String {
    use core::fmt::Write as _;
    let mut text = String::from("package generated\n\nimport \"fmt\"\n\n");
    for each in 0..count {
        let written = write!(
            text,
            "// f{each} greets.\nfunc f{each}(name string) string {{\n\treturn fmt.Sprintf(\"hello, %s\", name)\n}}\n\n"
        );
        assert_eq!(written, Ok(()), "writing to a String cannot fail");
    }
    assert!(!text.is_empty(), "generated workload must contain source");
    text
}

/// Compare generated sizes on independently initialized workers.
fn complexity() {
    // Each growth size starts with an independent worker and fresh buffers.
    let mut small = Duration::ZERO;
    let mut large = Duration::ZERO;
    link_provider(Workload::Growth(SIZE, &mut small));
    link_provider(Workload::Growth(4 * SIZE, &mut large));
    assert!(
        large < small * GROWTH_LIMIT,
        "fourfold input grew from {small:?} to {large:?}"
    );
}

/// Read all supported relations at both generated sizes.
#[divan::bench(args = [SIZE, 4 * SIZE])]
fn generated_every_relation(bencher: divan::Bencher<'_, '_>, count: usize) {
    let inputs = vec![(GENERATED_PATH.to_owned(), generated(count))];
    link_provider(Workload::Replay(bencher, inputs));
}

/// Pinned real-world Go corpus files loaded from `tests/fixtures/corpus`.
const CORPUS_FILES: &[(&str, &str)] = &[
    (
        "cobra_args.go",
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/corpus/cobra_args.go"
        )),
    ),
    (
        "cobra_command.go",
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/corpus/cobra_command.go"
        )),
    ),
    (
        "cobra_completions.go",
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/corpus/cobra_completions.go"
        )),
    ),
    (
        "cobra_flag_groups.go",
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/corpus/cobra_flag_groups.go"
        )),
    ),
    (
        "gin_context.go",
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/corpus/gin_context.go"
        )),
    ),
    (
        "gin_gin.go",
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/corpus/gin_gin.go"
        )),
    ),
    (
        "gin_routergroup.go",
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/corpus/gin_routergroup.go"
        )),
    ),
    (
        "gin_tree.go",
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/corpus/gin_tree.go"
        )),
    ),
    (
        "go_net_http_server.go",
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/corpus/go_net_http_server.go"
        )),
    ),
    (
        "go_sort_sort.go",
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/corpus/go_sort_sort.go"
        )),
    ),
    (
        "go_strings_builder.go",
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/corpus/go_strings_builder.go"
        )),
    ),
    (
        "logrus_entry.go",
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/corpus/logrus_entry.go"
        )),
    ),
    (
        "logrus_logger.go",
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/corpus/logrus_logger.go"
        )),
    ),
    (
        "prometheus_prometheus_registry.go",
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/corpus/prometheus_prometheus_registry.go"
        )),
    ),
    (
        "testify_assert_assertions.go",
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/corpus/testify_assert_assertions.go"
        )),
    ),
    (
        "testify_mock_mock.go",
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/corpus/testify_mock_mock.go"
        )),
    ),
    (
        "uuid_uuid.go",
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/corpus/uuid_uuid.go"
        )),
    ),
    (
        "viper_viper.go",
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/corpus/viper_viper.go"
        )),
    ),
    (
        "zap_logger.go",
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/corpus/zap_logger.go"
        )),
    ),
    (
        "zap_zapcore_entry.go",
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/corpus/zap_zapcore_entry.go"
        )),
    ),
];

/// Prepare the pinned samples in their declared order outside the timing loop.
fn pinned_inputs() -> Vec<(String, String)> {
    CORPUS_FILES
        .iter()
        .map(|&(path, text)| (path.to_owned(), text.to_owned()))
        .collect()
}

/// Read every pinned sample with one worker.
#[divan::bench(name = CORPUS_NAME)]
fn corpus_replay(bencher: divan::Bencher<'_, '_>) {
    let inputs = pinned_inputs();
    assert!(
        inputs.iter().any(|(_, text)| !text.is_empty()),
        "supply at least one nonempty pinned corpus sample"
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
