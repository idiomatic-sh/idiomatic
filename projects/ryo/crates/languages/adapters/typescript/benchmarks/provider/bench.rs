//! TypeScript provider workloads and linear-growth check: generated TypeScript source walked
//! through `ryo_typescript::factory::new`, exercising every answered catalog relation and checking N vs
//! 4N time scaling, plus the pinned corpus replay bench.

use ryo_language::{
    ByteSlice, Catalog as _, CatalogService, CellWord, ColumnNumber, ColumnSet, Coverage, Demand,
    FactAnswer, FieldRequest, FileId, FileTree, Instruments, LanguageConnection, LanguageNaming,
    MeasurementCount, NoteRequest, NumberedReader, OutcomeName, PointName, Relation, SourcePath,
    Symbols, TableFill, VisitRequest, WalkRequest, WordRequest,
};
use std::fmt::Write as _;
use std::path::Path;

/// How many blocks the generated file the growth check starts from declares.
const SIZE: usize = 2_500;

/// The growth of the time for four times the input beyond which the reading is not linear enough:
/// four is linear, sixteen quadratic.
const GROWTH_LIMIT: u32 = 5;

/// How many times the growth check reads each input: compares the fastest read of each size.
const ROUNDS: usize = 5;

/// The argument `cargo bench` passes to a bench and `cargo test` does not.
const BENCH_FLAG: &str = "--bench";

/// Silent `Instruments` kit for benchmark runs.
#[derive(Clone, Copy, Debug, Default)]
struct QuietKit;

impl Instruments for QuietKit {
    type Start = ();

    fn enter(&self, _point: PointName) -> Self::Start {}

    fn leave(&self, _start: Self::Start, _counts: &[MeasurementCount]) {}

    fn outcome(&self, _point: PointName, _outcome: OutcomeName) {}
}

/// Build the measured provider with quiet instrumentation.
fn provider() -> Result<LanguageConnection<QuietKit>, ryo_language::FixedNamesError> {
    let files = ryo_language::author::concepts::files::factory::new(QuietKit);
    let dictionaries = ryo_language::DictionaryFactory::new(QuietKit);
    ryo_typescript::factory::new(
        QuietKit,
        files,
        dictionaries,
        &mut ryo_language::OrdinaryRegistration(ryo_language::SymbolTableService),
    )
}

/// Column sink recycling buffers across fills and counting total rows written.
#[derive(Default)]
struct BenchSink {
    /// Spare buffers reused across columns.
    spare: Vec<Vec<CellWord>>,
    /// Number of rows observed in the most recently filled column.
    last_rows: usize,
    /// Whether column 0 has been observed since the last reset.
    saw_first_col: bool,
}

impl BenchSink {
    /// Resets per-fill counters while keeping pooled column capacities.
    fn reset(&mut self) {
        self.last_rows = 0_usize;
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
        }
        cells.clear();
        self.spare.push(cells);
    }
}

/// Precomputed relation and full-column demand pair.
struct RelationDemand {
    /// Catalog relation to fill.
    relation: Relation,
    /// Full-column demand matching `CatalogService.kinds(relation)`.
    demand: Demand,
}

/// Reusable walk state carried across timed iterations.
struct WalkState {
    /// File tree buffer reused across walks.
    tree: FileTree<QuietKit>,
    /// Symbol table reused across walks.
    symbols: Symbols,
    /// Column sink reused across fills.
    sink: BenchSink,
}
impl WalkState {
    /// Open the worker buffers once outside the measurement loop.
    fn new(trees: &impl ryo_language::FileTrees<Instruments = QuietKit>) -> Self {
        Self {
            tree: trees.empty(),
            symbols: Symbols::default(),
            sink: BenchSink::default(),
        }
    }
}

/// Builds a synthetic TypeScript module with `count` independent declarations and expressions.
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

/// Collects every non-tree catalog relation answered by `linked` with its full-column demand.
fn answered_demands(linked: &LanguageConnection<QuietKit>) -> Vec<RelationDemand> {
    let walk = linked.walk();
    CatalogService
        .all()
        .iter()
        .copied()
        .filter(|rel| {
            walk.coverage(*rel) == Coverage::Answers
                && !matches!(
                    rel,
                    Relation::SyntaxTree
                        | Relation::SyntaxChild
                        | Relation::SemanticSyntax
                        | Relation::SemanticChild
                )
        })
        .map(|relation| {
            let width = CatalogService.kinds(relation).len();
            let cols: Box<[ColumnNumber]> = (0..width)
                .map(|idx| ColumnNumber::from(u32::try_from(idx).unwrap_or(u32::MAX)))
                .collect();
            RelationDemand {
                relation,
                demand: Demand::Columns(ColumnSet(cols)),
            }
        })
        .collect()
}

/// Walks `text` as `path` and fills every relation in `demands`, returning total rows filled.
fn read(
    reader: &mut dyn NumberedReader<Instruments = QuietKit>,
    demands: &[RelationDemand],
    state: &mut WalkState,
    path: &str,
    text: &str,
) -> usize {
    let request = VisitRequest {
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
    let mut rows = 0_usize;
    let outcome = reader.visit(
        request,
        &mut state.tree,
        &mut state.symbols,
        &mut |file, _symbols| {
            for entry in demands {
                state.sink.reset();
                let answer = file.facts.fill(
                    entry.relation,
                    &entry.demand,
                    file.fact_words,
                    &mut state.sink,
                );
                assert!(
                    matches!(answer, FactAnswer::Answered(_)),
                    "bench fill for {:?} must answer: {answer:?}",
                    entry.relation
                );
                rows = rows.saturating_add(state.sink.last_rows);
            }
        },
    );
    assert!(outcome.is_ok(), "bench walk of {path} failed: {outcome:?}");
    rows
}

/// Returns the fastest wall duration across `ROUNDS` runs reading `text`.
fn timed(
    reader: &mut dyn NumberedReader<Instruments = QuietKit>,
    demands: &[RelationDemand],
    state: &mut WalkState,
    text: &str,
) -> std::time::Duration {
    let mut best = std::time::Duration::MAX;
    for _ in 0..ROUNDS {
        let start = std::time::Instant::now();
        let rows = read(reader, demands, state, "growth.ts", text);
        let elapsed = start.elapsed();
        assert!(rows > 0, "growth check must emit rows");
        if elapsed < best {
            best = elapsed;
        }
    }
    best
}

/// Asserts that 4x input scales within `GROWTH_LIMIT` when invoked under `--bench`.
fn complexity() {
    let linked = provider();
    assert!(
        linked.is_ok(),
        "typescript language should link cleanly: {:?}",
        linked.err()
    );
    let Ok(linked) = linked else {
        return;
    };
    let demands = answered_demands(&linked);
    let mut reader = linked.walk().open();
    let mut state = WalkState::new(&ryo_language::FileTreeFactory::new(QuietKit));
    let small = generated(SIZE);
    let large = generated(4 * SIZE);
    let small_time = timed(&mut *reader, &demands, &mut state, &small);
    let large_time = timed(&mut *reader, &demands, &mut state, &large);
    let limit = small_time.saturating_mul(GROWTH_LIMIT);
    assert!(
        large_time <= limit,
        "4x TypeScript input grew super-linearly: small={small_time:?}, large={large_time:?}, limit={limit:?}"
    );
}

fn main() {
    if std::env::args().any(|arg| arg == BENCH_FLAG) {
        complexity();
    }
    divan::main();
}

/// Generated TypeScript workload at `SIZE` and `4 * SIZE`, filling every answered relation.
#[divan::bench(args = [SIZE, 4 * SIZE])]
fn generated_every_relation(bencher: divan::Bencher<'_, '_>, functions: usize) {
    let text = generated(functions);
    let linked = provider();
    assert!(
        linked.is_ok(),
        "typescript language should link cleanly: {:?}",
        linked.err()
    );
    let Ok(linked) = linked else {
        return;
    };
    let demands = answered_demands(&linked);
    let mut reader = linked.walk().open();
    let mut state = WalkState::new(&ryo_language::FileTreeFactory::new(QuietKit));
    bencher.bench_local(|| {
        let rows = read(&mut *reader, &demands, &mut state, "generated.ts", &text);
        std::hint::black_box(rows)
    });
}

/// Replays pinned real-world files from `tests/fixtures/corpus` and `tests/fixtures/allocation`,
/// filling every answered catalog relation (setup hoisted outside the timed loop).
#[divan::bench]
fn pinned_corpus_every_relation(bencher: divan::Bencher<'_, '_>) {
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
    let mut loaded: Vec<(&str, String)> = Vec::with_capacity(fixture_paths.len());
    for (name, path) in &fixture_paths {
        let text = std::fs::read_to_string(path);
        assert!(
            text.is_ok(),
            "pinned benchmark fixture {} should be readable: {:?}",
            path.display(),
            text.err()
        );
        let Ok(text) = text else {
            return;
        };
        loaded.push((*name, text));
    }
    let linked = provider();
    assert!(
        linked.is_ok(),
        "typescript language should link cleanly: {:?}",
        linked.err()
    );
    let Ok(linked) = linked else {
        return;
    };
    let demands = answered_demands(&linked);
    let mut reader = linked.walk().open();
    let mut state = WalkState::new(&ryo_language::FileTreeFactory::new(QuietKit));
    bencher.bench_local(|| {
        let mut total = 0_usize;
        for (name, text) in &loaded {
            total = total.saturating_add(read(&mut *reader, &demands, &mut state, name, text));
        }
        std::hint::black_box(total)
    });
}
