//! Read generated inputs and a pinned corpus with one worker per workload.

use crate::wiring as fixture;
use core::fmt::Write as _;
use core::time::Duration;
use divan::{Bencher, Divan};
use ryo_language::CatalogServicePort as Catalog;
use ryo_language::CellColumn;
use ryo_language::CellWord;
use ryo_language::ColumnNumber;
use ryo_language::ColumnSet;
use ryo_language::Demand;
use ryo_language::FileId;
use ryo_language::Instruments;
use ryo_language::MeasurementCount;
use ryo_language::OutcomeName;
use ryo_language::PointName;
use ryo_language::Relation;
use ryo_language::TableFillServicePort as TableFill;
use ryo_language::TreesServicePort as FileTrees;
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::author::concepts::token_words::interface::TokenWordsServicePort;
use ryo_language::author::types::ByteSlice;
use ryo_language::author::types::ProjectDependencies;
use ryo_language::author::types::SourcePath;
use ryo_language::connection::concepts::facts::interface::CatalogFillServicePort as _;
use ryo_language::connection::concepts::facts::interface::FileFactsServicePort as FactSource;
use ryo_language::connection::concepts::typed_reader::interface::NumberedConsumerServicePort as NumberedConsumer;
use ryo_language::connection::concepts::typed_reader::interface::TypedReaderServicePort as TypedReader;
use ryo_language::connection::concepts::typed_reader::interface::{
    ConsumeServicePort, VisitServicePort as _,
};
use ryo_language::connection::concepts::typed_reader::types::NumberedFile;
use ryo_language::connection::concepts::walk_engine::interface::WalkEngineServicePort as WalkEngine;
use ryo_language::connection::errors::WalkError;
use ryo_language::connection::types::Coverage;
use ryo_language::connection::types::FactAnswer;
use ryo_language::connection::types::LanguageNaming;
use ryo_language::connection::types::NoteRequest;
use ryo_language::connection::types::VisitRequest;
use ryo_language::connection::types::WalkRequest;
use ryo_language::connection::types::WordRequest;
use ryo_language::connection::types::{FieldRequest, FillDemand};
use ryo_language::project::types::TextRoles;
use ryo_language::walk::concepts::numbered::interface::NumberedServicePort as _;
use ryo_language::walk::concepts::registrar::interface::RegistrarServicePort;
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
    fn take(&mut self) -> CellColumn {
        CellColumn(self.pool.pop().unwrap_or_default())
    }

    fn column(&mut self, cells: CellColumn) {
        let cells = cells.0;
        let _measured = std::hint::black_box(&cells);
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
    type Session<'a, F: FactSource + 'a> = BenchSession<'a, F>;
}
/// The current file's deferred facts and the sink reused across rounds.
struct BenchSession<'a, F>(&'a mut BenchVisit, &'a mut F);
impl<'a, F> From<(&'a mut BenchVisit, &'a mut F)> for BenchSession<'a, F> {
    fn from((visit, facts): (&'a mut BenchVisit, &'a mut F)) -> Self {
        Self(visit, facts)
    }
}
impl<F: FactSource> ConsumeServicePort for BenchSession<'_, F> {
    fn consume(self, file: NumberedFile<'_>, _symbols: &mut Symbols) {
        let Self(visit, facts) = self;
        let mut rows_total = 0_usize;
        for (relation, demand) in &visit.demands {
            visit.sink.recycle();
            let answer = F::Fill::from((&mut *facts, &mut visit.sink)).fill(
                *relation,
                demand,
                file.fact_words,
            );
            assert!(
                !matches!(answer, FactAnswer::Refused(_)),
                "benchmark fill unexpectedly refused {relation:?}: {answer:?}"
            );
            rows_total += visit.sink.columns.first().map_or(0, Vec::len);
        }
        let _rows = core::hint::black_box(rows_total);
    }
}

/// Ask for every column of every supported relation supplied by the provider.
fn planned(catalog: &impl Catalog) -> Vec<(Relation, Demand)> {
    catalog
        .all()
        .iter()
        .copied()
        .filter(|relation| {
            !matches!(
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
        .collect()
}
/// Limit the measured requests to the supported Go relations.
fn demands(mut reads: Vec<(Relation, Demand)>, walk: &impl WalkEngine) -> Vec<(Relation, Demand)> {
    reads.retain(|(relation, _)| walk.coverage(*relation) == Coverage::Answers);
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
                fills: FillDemand::Unwanted,
            },
            naming: LanguageNaming::Detected,
            notes: NoteRequest::Unwanted,
            words: WordRequest::Unwanted,
        };
        // The typed reader resets tree columns, scratch and dictionaries on reuse.
        // Word collection is disabled and the consumer leaves the symbol arena untouched.
        R::Session::from((&mut self.reader, &mut self.consumer)).visit(visit, &mut self.symbols)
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
    Replay(Bencher<'a, 'b>, Vec<(String, String)>),
}

/// Bind a real token policy and file storage for the measured provider.
struct BenchRegistration<S, T>(S, T);
impl<S, T: FileTrees> RegistrarServicePort for BenchRegistration<S, T>
where
    S: TokenWordsServicePort<Table: Send + Sync + 'static> + Clone + Send + Sync + 'static,
{
    type Trees = T;
    fn trees(&self) -> &T {
        &self.1
    }
    type Table = S;
    fn symbol_table(&self) -> S {
        self.0.clone()
    }
}
/// Choose the worker dependencies and run one workload.
fn link_provider(workload: Workload<'_, '_>) {
    let kit = QuietKit;
    let dependencies = || ProjectDependencies {
        files: ryo_language::author::concepts::files::factory::new(kit),
        context: ryo_language::author::concepts::project_context::factory::new(kit),
    };
    let dictionaries = ryo_provider_fixtures::dictionaries(kit);
    let registrar = BenchRegistration(
        ryo_language::author::concepts::token_words::factory::new(fixture::table(kit), kit),
        ryo_provider_fixtures::trees(kit),
    );
    let words = dictionaries.clone();
    let lookup = FileTrees::lookup(registrar.trees()).clone();
    let selected = ryo_language::factory::new(QuietKit, dependencies, move |observer: QuietKit| {
        TextRoles {
            dictionaries: words.clone(),
            lookup: lookup.clone(),
            cells: ryo_provider_fixtures::cells(observer),
            source: fixture::source(observer),
            diagnostics: ryo_language::author::concepts::diagnostics::factory::new(
                observer,
                words.clone(),
                ryo_provider_fixtures::cells(observer),
            ),
            relations: ryo_provider_fixtures::terms(observer),
        }
    });
    let catalog = ryo_provider_fixtures::catalog(kit);
    let requests = planned(&catalog);
    let registration = ryo_go::factory::new(
        selected,
        dictionaries,
        ryo_provider_fixtures::cells(kit),
        catalog,
        ryo_provider_fixtures::description(kit),
        &registrar,
    );
    assert!(
        registration.is_ok(),
        "Go benchmark registration failed with {:?}",
        registration.as_ref().err()
    );
    let Ok(linked) = registration else { return };
    let walk = linked.as_ref().walk.as_ref();
    let consumer = BenchVisit {
        demands: demands(requests, walk),
        sink: BenchSink::default(),
    };
    let mut worker = BenchmarkService::new(walk.open_typed(), Symbols::default(), consumer);
    match workload {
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
}

/// Build a representative source with the requested number of items.
fn generated(count: usize) -> String {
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
fn generated_every_relation(bencher: Bencher<'_, '_>, count: usize) {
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
fn corpus_replay(bencher: Bencher<'_, '_>) {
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
    Divan::default()
        .max_time(Duration::from_secs(10))
        .config_with_args()
        .main();
}

#[path = "../../tests/support/provider/factory.rs"]
mod wiring;
