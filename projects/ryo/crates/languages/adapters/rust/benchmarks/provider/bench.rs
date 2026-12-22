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
use ryo_language::connection::concepts::facts::interface::NamedFillServicePort as _;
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
use ryo_language::connection::types::{FileRelation, FileRows, NamedRequest};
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
    /// Additional declared Rust relation.
    named: [&'static FileRelation; 1],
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
        visit.sink.recycle();
        let request = NamedRequest {
            relations: &visit.named,
            words: file.named_words,
        };
        let answers = F::Named::from((facts, &mut [&mut visit.sink])).named(request);
        assert!(
            matches!(answers.0.as_slice(), [Ok(FileRows::Complete)]),
            "benchmark mention fill failed: {answers:?}"
        );
        rows_total += visit.sink.columns.first().map_or(0, Vec::len);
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
/// Limit the measured requests to the supported Rust relations.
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
    /// Time one generated Rust document.
    Generated(Bencher<'a, 'b>, String),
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
    let keys = ryo_language::author::concepts::keys::factory::new(QuietKit);
    let selected = ryo_language::factory::new(QuietKit, dependencies, move |observer: QuietKit| {
        TextRoles {
            dictionaries: words.clone(),
            lookup: lookup.clone(),
            cells: ryo_provider_fixtures::cells(observer),
            source: (),
            diagnostics: (),
            relations: fixture::roles(observer, keys.clone()),
        }
    });
    let catalog = ryo_provider_fixtures::catalog(kit);
    let requests = planned(&catalog);
    let registration = ryo_rust::factory::new(
        selected,
        dictionaries,
        ryo_provider_fixtures::cells(kit),
        catalog,
        ryo_provider_fixtures::description(kit),
        &registrar,
    );
    assert!(
        registration.is_ok(),
        "Rust benchmark registration failed with {:?}",
        registration.as_ref().err()
    );
    let Ok(linked) = registration else { return };
    let walk = linked.as_ref().walk.as_ref();
    let declarations = walk.named_declarations();
    assert_eq!(
        declarations.len(),
        1,
        "Rust must expose exactly one named relation for the mention workload"
    );
    let [mention] = declarations else {
        return;
    };
    assert_eq!(
        mention.name,
        ryo_language::NameRef::literal("mention"),
        "the Rust workload requires mention"
    );
    let consumer = BenchVisit {
        named: [mention],

        demands: demands(requests, walk),
        sink: BenchSink::default(),
    };
    let mut worker = BenchmarkService::new(walk.open_typed(), Symbols::default(), consumer);
    match workload {
        Workload::Growth(count, elapsed) => {
            *elapsed = worker.timed(&generated(count));
        }
        Workload::Generated(bencher, text) => {
            bencher.bench_local(|| {
                assert_eq!(
                    worker.read(GENERATED_PATH, &text),
                    Ok(()),
                    "reading {GENERATED_PATH}"
                );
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
}

/// Build a representative source with the requested number of items.
fn generated(count: usize) -> String {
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
fn generated_every_relation(bencher: Bencher<'_, '_>, count: usize) {
    link_provider(Workload::Generated(bencher, generated(count)));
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
