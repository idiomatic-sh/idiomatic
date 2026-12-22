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
use ryo_language::author::types::{
    GivenProjectInventory, ObservedEntries, ProjectSearchScope, Repository, RootPath,
};
use ryo_language::connection::concepts::facts::interface::CatalogFillServicePort as _;
use ryo_language::connection::concepts::facts::interface::FileFactsServicePort as FactSource;
use ryo_language::connection::concepts::manifest::types::ManifestFile;
use ryo_language::connection::concepts::manifest::types::ProjectRequest;
use ryo_language::connection::concepts::project_rows::types::{Delivery, ProjectFileRows};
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
use ryo_language::project::concepts::linked::interface::LinkedServicePort;
use ryo_language::project::types::ReaderRoles;
use ryo_language::project::types::TextRoles;
use ryo_language::walk::concepts::numbered::interface::NumberedServicePort as _;
use ryo_language::walk::concepts::registrar::interface::RegistrarServicePort;
use ryo_python::settings::Settings;
use std::io::Result as IoResult;
use std::path::Path;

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
#[derive(Debug, Default)]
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
    fn recycle(&mut self) {
        self.last_rows = 0_usize;
        self.first_cell = None;
        self.saw_first_col = false;
    }
}

impl TableFill for BenchSink {
    fn take(&mut self) -> CellColumn {
        CellColumn(self.spare.pop().unwrap_or_default())
    }

    fn column(&mut self, cells: CellColumn) {
        let mut cells = cells.0;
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
        let mut total_rows = 0_usize;
        for (relation, demand) in &visit.demands {
            visit.sink.recycle();
            let answer = F::Fill::from((&mut *facts, &mut visit.sink)).fill(
                *relation,
                demand,
                file.fact_words,
            );
            assert!(
                matches!(answer, FactAnswer::Answered(_)),
                "benchmark fill did not answer {relation:?}: {answer:?}"
            );
            total_rows = total_rows.saturating_add(visit.sink.last_rows);
            if visit.probe_function && *relation == Relation::Function {
                assert!(
                    visit.sink.first_cell.is_some(),
                    "generated Function rows must supply a key"
                );
                let Some(key) = visit.sink.first_cell else {
                    continue;
                };
                let lookup = Demand::Key {
                    column: ColumnNumber::from(0_u32),
                    key,
                };
                visit.sink.recycle();
                let keyed = F::Fill::from((&mut *facts, &mut visit.sink)).fill(
                    *relation,
                    &lookup,
                    file.fact_words,
                );
                assert!(
                    matches!(keyed, FactAnswer::Answered(_)),
                    "keyed Function fill must answer: {keyed:?}"
                );
                assert_eq!(
                    visit.sink.first_cell,
                    Some(key),
                    "keyed lookup must return the selected function"
                );
                total_rows = total_rows.saturating_add(visit.sink.last_rows);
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

/// Limit the measured requests to the supported Python relations.
fn demands(mut reads: Vec<(Relation, Demand)>, walk: &impl WalkEngine) -> Vec<(Relation, Demand)> {
    reads.retain(|(relation, _)| walk.coverage(*relation) == Coverage::Answers);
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
    /// Resolve a dependency or workspace using the selected manifest format.
    Manifest(Bencher<'a, 'b>, Vec<ManifestFile>, Relation),
    /// Check scaling on generated sources.
    Growth,
    /// Fill Function, look up its first key and then fill Reference.
    Keyed(Bencher<'a, 'b>, String),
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
    let table = fixture::table(kit);
    let registrar = BenchRegistration(
        ryo_language::author::concepts::token_words::factory::new(table, kit),
        ryo_provider_fixtures::trees(kit),
    );
    let words = dictionaries.clone();
    let lookup = FileTrees::lookup(registrar.trees()).clone();
    let selected = ryo_language::factory::new(QuietKit, dependencies, move |observer: QuietKit| {
        TextRoles {
            dictionaries: words.clone(),
            lookup: lookup.clone(),
            cells: ryo_provider_fixtures::cells(observer),
            source: ReaderRoles {
                terms: ryo_provider_fixtures::terms(observer),
                selector: ryo_language::walk::factory::new(observer),
            },
            diagnostics: ryo_language::author::concepts::diagnostics::factory::new(
                observer,
                words.clone(),
                ryo_provider_fixtures::cells(observer),
            ),
            relations: Settings::default(),
        }
    });
    let catalog = ryo_provider_fixtures::catalog(kit);
    let requests = planned(&catalog);
    let registration = ryo_python::factory::new(
        selected,
        dictionaries,
        ryo_provider_fixtures::cells(kit),
        catalog,
        ryo_provider_fixtures::description(kit),
        &registrar,
    );
    assert!(
        registration.is_ok(),
        "Python benchmark registration failed with {:?}",
        registration.as_ref().err()
    );
    let Ok(linked) = registration else { return };
    let walk = linked.as_ref().walk.as_ref();
    let probe_function = matches!(workload, Workload::Keyed(..));
    let open = || {
        let mut reads = demands(requests, walk);
        if probe_function {
            reads.retain(|(relation, _)| {
                matches!(relation, Relation::Function | Relation::Reference)
            });
        }
        let consumer = BenchVisit {
            demands: reads,
            probe_function,
            sink: BenchSink::default(),
        };
        BenchmarkService::new(walk.open_typed(), Symbols::default(), consumer)
    };
    match workload {
        Workload::Manifest(bencher, manifests, wanted) => {
            bench_project(
                bencher,
                &manifests,
                wanted,
                linked.as_ref().project.as_ref(),
            );
        }
        Workload::Growth => {
            let mut worker = open();
            let small = worker.timed(&generated(SIZE));
            // Open a reader with fresh file storage for each growth size.
            worker.reader = walk.open_typed();
            worker.symbols = Symbols::default();
            worker.consumer.sink = BenchSink::default();
            let large = worker.timed(&generated(4 * SIZE));
            assert!(
                large < small.saturating_mul(GROWTH_LIMIT),
                "fourfold input grew from {small:?} to {large:?}"
            );
        }
        Workload::Keyed(bencher, text) => {
            let mut worker = open();
            bencher.bench_local(|| {
                assert_eq!(worker.read(GENERATED_PATH, &text), Ok(()), "keyed walk");
            });
        }
        Workload::Replay(bencher, inputs) => {
            let mut worker = open();
            bencher.bench_local(|| {
                for (path, text) in &inputs {
                    assert_eq!(worker.read(path, text), Ok(()), "reading {path}");
                }
            });
        }
    }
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
fn generated_every_relation(bencher: Bencher<'_, '_>, count: usize) {
    let inputs = vec![(GENERATED_PATH.to_owned(), generated(count))];
    link_provider(Workload::Replay(bencher, inputs));
}

/// Time a whole and keyed Function fill followed by a whole Reference fill.
#[divan::bench(args = [2_000_usize, 8_000_usize])]
fn fillers_whole_and_by_key(bencher: Bencher<'_, '_>, functions: usize) {
    link_provider(Workload::Keyed(bencher, generated(functions)));
}

/// Load only the published Python allocation sample before timing.
fn pinned_inputs() -> IoResult<Vec<(String, String)>> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/allocation");
    let path = "bindings.py";
    let contents = std::fs::read_to_string(root.join(path))?;
    Ok(vec![(path.to_owned(), contents)])
}

/// Read every pinned sample with one worker.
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
    Divan::default()
        .max_time(Duration::from_secs(10))
        .config_with_args()
        .main();
}

mod performance;
#[path = "../../tests/support/provider/factory.rs"]
mod wiring;

/// Validate the production project result before timing repeated reads on the same worker.
fn bench_project(
    bencher: Bencher<'_, '_>,
    manifests: &[ManifestFile],
    wanted: Relation,
    project: &impl LinkedServicePort,
) {
    let paths: Vec<_> = manifests.iter().map(|file| file.path.clone()).collect();
    let notes = vec![ByteSlice::from(&b""[..]); paths.len()];
    let request = ProjectRequest {
        root: &RootPath::from(".".to_owned()),
        repository: Repository::Given,
        search_scope: &ProjectSearchScope::default(),
        given_inventory: &GivenProjectInventory::default(),
        observed_entries: &ObservedEntries::default(),
        manifests,
        files: &paths,
        notes: &notes,
        wanted: &[wanted],
    };
    let read = || {
        let mut rows = ProjectFileRows::default();
        let mut symbols = Symbols::default();
        let result = project.project(&request, &mut symbols, &mut rows);
        assert!(result.is_ok(), "manifest resolution failed");
        (rows, symbols)
    };
    let (mut rows, _symbols) = read();
    let mut answer = ryo_provider_fixtures::collect(QuietKit);
    let Delivery = Delivery::from((&mut rows, &mut answer));
    assert_eq!(
        answer.rows().get(&wanted).map(Vec::len),
        Some(1),
        "expected one {wanted:?} row"
    );
    bencher.bench_local(read);
}
