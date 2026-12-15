//! Read generated inputs and a pinned corpus with one worker per workload.
use core::time::Duration;
use ryo_language::ProjectInputsServicePort as _;
use ryo_language::walk::interface::WalkProviderServicePort;
use ryo_language::{
    ByteSlice, Catalog, CatalogService, CellWord, ColumnNumber, ColumnSet, Coverage, Demand,
    Dictionaries, FactAnswer, FactSource, FieldRequest, FileId, FileRows, Instruments,
    LanguageBuild, LanguageName, LanguageNaming, LanguageRegistration, MeasurementCount,
    NamedRequest, NoteRequest, NumberedConsumer, NumberedFile, NumberedWalk, OutcomeName,
    PointName, ProjectEngine, RegistrationServicePort, Relation, SourcePath, SymbolTable,
    SymbolTableService, Symbols, TableFill, TypedReader, VisitRequest, WalkEngine, WalkError,
    WalkFactoryServicePort, WalkRequest, WordRequest,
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
const GENERATED_PATH: &str = "lib.rs";
/// Independently pinned set of supported non-tree relations.
const EXPECTED_RELATIONS: &[Relation] = &[
    Relation::Annotates,
    Relation::Assigns,
    Relation::AttributePath,
    Relation::CallArgument,
    Relation::Comment,
    Relation::Decorates,
    Relation::Defines,
    Relation::ExpressionShape,
    Relation::Function,
    Relation::Inherits,
    Relation::NumericLiteral,
    Relation::Parameter,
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
    /// The Rust mention relation requested after the catalog reads.
    named: [&'static ryo_language::FileRelation; 1],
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
        self.sink.recycle();
        let request = NamedRequest {
            relations: &self.named,
            words: file.named_words,
        };
        let answers = file.facts.named(request, &mut [&mut self.sink]);
        assert!(
            matches!(answers.as_slice(), [Ok(FileRows::Complete)]),
            "benchmark mention fill failed: {answers:?}"
        );
        rows_total += self.sink.columns.first().map_or(0, Vec::len);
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
        let declarations = walk.named_declarations();
        assert_eq!(
            declarations.len(),
            1,
            "Rust must expose exactly one named relation for the mention workload"
        );
        let [mention] = declarations else {
            return None;
        };
        assert_eq!(
            mention.name,
            ryo_language::NameRef::literal("mention"),
            "the Rust workload requires mention"
        );
        let consumer = BenchVisit {
            named: [mention],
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
            source: (),
            diagnostics: (),
            relations: ryo_language::ExpansionRoles {
                elements: ryo_language::ElementReadsService,
                decoded: ryo_language::DecodedService,
                symbols: SymbolTableService,
                names: ryo_language::NamesService,
                builders: ryo_language::BuildersService,
                expansion_marks: ryo_language::ExpansionMarksService,
                shapes: ryo_language::ShapesService,
                index: ryo_language::factory::new(observer).shapes(),
            },
        },
    })
    .registration();
    let linked = ryo_rust::factory::new(kit, selected, dictionaries, &mut registrar);
    assert!(
        matches!(linked, Ok(Some(()))),
        "register workload once: {linked:?}"
    );
    assert!(registrar.0.is_none(), "provider must register the workload");
}

/// Build a representative source with the requested number of items.
fn generated(count: usize) -> String {
    use core::fmt::Write as _;
    let mut text = String::from("use std::fmt::Debug;\n");
    for each in 0..count {
        let prev = each.saturating_sub(1);
        let written = write!(
            text,
            "\n#[derive(Debug)]\npub struct Item{each} {{\n    pub value: u64,\n}}\n\npub fn function_{each}(input: &Item{each}) -> u64 {{\n    let doubled = input.value * 2;\n    let _ = format!(\"{{}}\", alpha_{each});\n    if doubled > {each} {{\n        function_{prev}(&Item{prev} {{ value: doubled }})\n    }} else {{\n        doubled\n    }}\n}}\n",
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

/// Pinned real-world Rust corpus files loaded from `tests/fixtures/corpus`.
const CORPUS_FILES: &[(&str, &str)] = &[
    (
        "ruff_cache_key.rs",
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/corpus/ruff_cache_key.rs"
        )),
    ),
    (
        "ruff_cursor.rs",
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/corpus/ruff_cursor.rs"
        )),
    ),
    (
        "ruff_lexer.rs",
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/corpus/ruff_lexer.rs"
        )),
    ),
    (
        "ruff_line_index.rs",
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/corpus/ruff_line_index.rs"
        )),
    ),
    (
        "ruff_range.rs",
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/corpus/ruff_range.rs"
        )),
    ),
    (
        "ruff_string.rs",
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/corpus/ruff_string.rs"
        )),
    ),
    (
        "ruff_vec.rs",
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/corpus/ruff_vec.rs"
        )),
    ),
    (
        "ryo_links_service.rs",
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/corpus/ryo_links_service.rs"
        )),
    ),
    (
        "ryo_module_tree_service.rs",
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/corpus/ryo_module_tree_service.rs"
        )),
    ),
    (
        "ryo_packages_service.rs",
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/corpus/ryo_packages_service.rs"
        )),
    ),
    (
        "ryo_parse_service.rs",
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/corpus/ryo_parse_service.rs"
        )),
    ),
    (
        "ryo_relations_service.rs",
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/corpus/ryo_relations_service.rs"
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
