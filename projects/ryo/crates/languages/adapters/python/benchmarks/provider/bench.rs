//! Python provider workloads and linear-growth check: generated Python source walked through
//! `ryo_python::factory::new`, exercising every answered catalog relation (whole and keyed fills) and
//! checking N vs 4N time scaling, plus the pinned allocation corpus replay bench.

use ryo_language::{
    ByteSlice, Catalog as _, CatalogService, CellWord, ColumnNumber, ColumnSet, Coverage, Demand,
    FactAnswer, FieldRequest, FileId, FileTree, Instruments, LanguageConnection, LanguageNaming,
    MeasurementCount, NoteRequest, NumberedReader, OutcomeName, PointName, Relation, SourcePath,
    Symbols, TableFill, VisitRequest, WalkRequest, WordRequest,
};
use ryo_python::settings::parser_settings::value::PythonParserSettings;
use std::fmt::Write as _;
use std::path::Path;

/// How many functions the generated file the growth check starts from declares.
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
    let settings = PythonParserSettings::default();
    let files = ryo_language::author::concepts::files::factory::new(QuietKit);
    let dictionaries = ryo_language::DictionaryFactory::new(QuietKit);
    ryo_python::factory::new(
        QuietKit,
        (settings, files),
        dictionaries,
        &mut ryo_language::OrdinaryRegistration,
    )
}

/// Column sink recycling buffers across fills and counting total rows written.
#[derive(Default)]
struct BenchSink {
    /// Spare buffers reused across columns.
    spare: Vec<Vec<CellWord>>,
    /// Number of rows observed in the most recently filled column.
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
        cells.clear();
        self.spare.push(cells);
    }
}

/// Precomputed relation and full-column demand pair.
struct RelationDemand {
    /// Catalog relation to fill.
    relation: Relation,
    /// Demand requesting all columns of `relation`.
    demand: Demand,
}

/// Builds the list of all non-tree catalog relations Python answers with full-column demands.
fn answered_demands(linked: &LanguageConnection<QuietKit>) -> Vec<RelationDemand> {
    let walk = linked.walk();
    CatalogService
        .all()
        .iter()
        .copied()
        .filter(|&rel| {
            walk.coverage(rel) == Coverage::Answers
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

fn main() {
    if std::env::args().any(|argument| argument == BENCH_FLAG) {
        complexity();
    }
    divan::Divan::default()
        .max_time(std::time::Duration::from_secs(10))
        .config_with_args()
        .main();
}

/// Generates a Python module of `count` functions, each with parameters, a call, a string, and a comment.
fn generated(count: usize) -> String {
    let mut text = String::from("from typing import Any\n\n");
    for each in 0..count {
        let written = write!(
            text,
            "# f_{each} greets.\ndef f_{each}(name: str) -> str:\n    return f\"hello, {{name}}\"\n\n"
        );
        assert_eq!(written, Ok(()), "writing generated Python cannot fail");
    }
    text
}

/// Reusable per-file walk buffers hoisted outside timed loops.
struct WalkState {
    /// Reusable file tree arena.
    tree: FileTree<QuietKit>,
    /// Reusable symbol table arena.
    symbols: Symbols,
    /// Reusable column buffer pool.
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

/// Walks `text` with pre-opened `reader` and fills every answered catalog relation into `state`,
/// returning total rows written across all relations.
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
            fields: FieldRequest::Unwanted,
        },
        naming: LanguageNaming::Detected,
        notes: NoteRequest::Unwanted,
        words: WordRequest::Unwanted,
    };
    let mut total_rows = 0_usize;
    let outcome = reader.visit(
        request,
        &mut state.tree,
        &mut state.symbols,
        &mut |file, _symbols| {
            for item in demands {
                state.sink.reset();
                let answer = file.facts.fill(
                    item.relation,
                    &item.demand,
                    file.fact_words,
                    &mut state.sink,
                );
                assert!(
                    matches!(answer, FactAnswer::Answered(_)),
                    "benchmark fill did not answer {:?}: {answer:?}",
                    item.relation
                );
                total_rows = total_rows.saturating_add(state.sink.last_rows);
            }
        },
    );
    assert!(
        outcome.is_ok(),
        "benchmark walk of {path} failed: {outcome:?}"
    );
    assert!(
        total_rows > 0_usize,
        "benchmark walk of {path} must produce non-zero rows"
    );
    total_rows
}

/// Fastest wall-clock duration across `ROUNDS` full reads of `text`.
fn timed(
    reader: &mut dyn NumberedReader<Instruments = QuietKit>,
    demands: &[RelationDemand],
    text: &str,
) -> std::time::Duration {
    let mut state = WalkState::new(&ryo_language::FileTreeFactory::new(QuietKit));
    std::iter::repeat_with(|| {
        let started = std::time::Instant::now();
        let rows = read(reader, demands, &mut state, "generated.py", text);
        let _kept = std::hint::black_box(rows);
        started.elapsed()
    })
    .take(ROUNDS)
    .min()
    .unwrap_or_default()
}

/// Checks that 4x larger input does not exceed `GROWTH_LIMIT` times the smaller input's wall time.
fn complexity() {
    let linked = provider();
    assert!(
        linked.is_ok(),
        "python language should link cleanly: {:?}",
        linked.err()
    );
    let Ok(linked) = linked else {
        return;
    };
    let demands = answered_demands(&linked);
    let mut reader = linked.walk().open();
    let small = timed(&mut *reader, &demands, &generated(SIZE));
    let large = timed(&mut *reader, &demands, &generated(4 * SIZE));
    assert!(
        large < small * GROWTH_LIMIT,
        "reading four times the file took {large:?} against {small:?}: the reading grows faster than linearly"
    );
}

/// Walks a generated Python file of `functions` functions and fills every answered catalog
/// relation: N and 4N (setup hoisted outside the timed loop).
#[divan::bench(args = [SIZE, 4 * SIZE])]
fn generated_every_relation(bencher: divan::Bencher<'_, '_>, functions: usize) {
    let text = generated(functions);
    let linked = provider();
    assert!(
        linked.is_ok(),
        "python language should link cleanly: {:?}",
        linked.err()
    );
    let Ok(linked) = linked else {
        return;
    };
    let demands = answered_demands(&linked);
    let mut reader = linked.walk().open();
    let mut state = WalkState::new(&ryo_language::FileTreeFactory::new(QuietKit));
    bencher.bench_local(|| {
        let rows = read(&mut *reader, &demands, &mut state, "generated.py", &text);
        std::hint::black_box(rows)
    });
}

/// Exercises both whole-relation fills and keyed fills (`Demand::Key`) on generated Python source.
#[divan::bench(args = [2_000_usize, 8_000_usize])]
fn fillers_whole_and_by_key(bencher: divan::Bencher<'_, '_>, functions: usize) {
    let text = generated(functions);
    let linked = provider();
    assert!(
        linked.is_ok(),
        "python language should link cleanly: {:?}",
        linked.err()
    );
    let Ok(linked) = linked else {
        return;
    };
    let fn_cols: Box<[ColumnNumber]> = (0..CatalogService.kinds(Relation::Function).len())
        .map(|idx| ColumnNumber::from(u32::try_from(idx).unwrap_or(u32::MAX)))
        .collect();
    let fn_whole = Demand::Columns(ColumnSet(fn_cols));
    let ref_cols: Box<[ColumnNumber]> = (0..CatalogService.kinds(Relation::Reference).len())
        .map(|idx| ColumnNumber::from(u32::try_from(idx).unwrap_or(u32::MAX)))
        .collect();
    let ref_whole = Demand::Columns(ColumnSet(ref_cols));
    let mut reader = linked.walk().open();
    let mut tree = ryo_language::FileTrees::empty(&ryo_language::FileTreeFactory::new(QuietKit));
    let mut symbols = Symbols::default();
    let mut sink = BenchSink::default();

    bencher.bench_local(|| {
        let request = VisitRequest {
            request: WalkRequest {
                path: SourcePath::from("generated.py"),
                file: FileId::from(0_u32),
                source: ByteSlice::from(text.as_bytes()),
                fields: FieldRequest::Unwanted,
            },
            naming: LanguageNaming::Detected,
            notes: NoteRequest::Unwanted,
            words: WordRequest::Unwanted,
        };
        let mut total_rows = 0_usize;
        let outcome = reader.visit(request, &mut tree, &mut symbols, &mut |file, _symbols| {
            sink.reset();
            let fn_ans = file
                .facts
                .fill(Relation::Function, &fn_whole, file.fact_words, &mut sink);
            assert!(
                matches!(fn_ans, FactAnswer::Answered(_)),
                "whole Function fill must answer: {fn_ans:?}"
            );
            total_rows = total_rows.saturating_add(sink.last_rows);
            if let Some(first_word) = sink.first_cell {
                let key_demand = Demand::Key {
                    column: ColumnNumber::from(0_u32),
                    key: first_word,
                };
                sink.reset();
                let keyed_ans =
                    file.facts
                        .fill(Relation::Function, &key_demand, file.fact_words, &mut sink);
                assert!(
                    matches!(keyed_ans, FactAnswer::Answered(_)),
                    "keyed Function fill must answer: {keyed_ans:?}"
                );
                total_rows = total_rows.saturating_add(sink.last_rows);
            }

            sink.reset();
            let ref_ans =
                file.facts
                    .fill(Relation::Reference, &ref_whole, file.fact_words, &mut sink);
            assert!(
                matches!(ref_ans, FactAnswer::Answered(_)),
                "whole Reference fill must answer: {ref_ans:?}"
            );
            total_rows = total_rows.saturating_add(sink.last_rows);
        });
        assert!(
            outcome.is_ok(),
            "fillers_whole_and_by_key walk failed: {outcome:?}"
        );
        assert!(
            total_rows > 0_usize,
            "fillers_whole_and_by_key must produce non-zero rows"
        );
        std::hint::black_box(total_rows)
    });
}

/// Walks and fills every answered relation on the pinned real-world fixture loaded from
/// `tests/fixtures/allocation/bindings.py` (setup hoisted outside the timed loop).
#[divan::bench]
fn pinned_allocation_corpus(bencher: divan::Bencher<'_, '_>) {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/allocation/bindings.py");
    let text = std::fs::read_to_string(&path);
    assert!(
        text.is_ok(),
        "pinned benchmark fixture {} should be readable: {:?}",
        path.display(),
        text.err()
    );
    let Ok(text) = text else {
        return;
    };
    let linked = provider();
    assert!(
        linked.is_ok(),
        "python language should link cleanly: {:?}",
        linked.err()
    );
    let Ok(linked) = linked else {
        return;
    };
    let demands = answered_demands(&linked);
    let mut reader = linked.walk().open();
    let mut state = WalkState::new(&ryo_language::FileTreeFactory::new(QuietKit));
    bencher.bench_local(|| {
        let rows = read(&mut *reader, &demands, &mut state, "bindings.py", &text);
        std::hint::black_box(rows)
    });
}
