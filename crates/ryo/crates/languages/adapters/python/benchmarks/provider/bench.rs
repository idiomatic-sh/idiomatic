//! Python provider workloads and linear-growth check: generated Python source walked through
//! `ryo_python::linked`, exercising every catalog relation and checking N vs 4N time scaling.

use ryo_language::{
    ByteSlice, Catalog as _, CatalogService, CellWord, ColumnNumber, ColumnSet, Demand,
    FieldRequest, FileId, FilePath, FileProject, FileTree, Instruments, LanguageNaming,
    MeasurementCount, NoteRequest, ObservedEntries, ObservedEntryState, OutcomeName, PointName,
    ProjectSearchScope, Relation, RelationNeeds, SourcePath, Symbols, TableFill, VisitRequest,
    WalkRequest,
};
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

/// Empty project bridge for standalone benchmark walks.
#[derive(Clone, Debug, Default)]
struct EmptyProject {
    /// Empty search scope.
    scope: ProjectSearchScope,
}

impl FileProject for EmptyProject {
    fn entry(&self, _path: &Path) -> ObservedEntryState {
        ObservedEntryState::Unknown
    }

    fn entries(&self, _paths: &[FilePath]) -> ObservedEntries {
        ObservedEntries::new(Vec::new())
    }

    fn search_scope(&self) -> &ProjectSearchScope {
        &self.scope
    }
}

/// Column sink discarding filled cells during benchmark fills.
#[derive(Default)]
struct BenchSink {
    /// Spare buffers reused across columns.
    spare: Vec<Vec<CellWord>>,
}

impl TableFill for BenchSink {
    fn take(&mut self) -> Vec<CellWord> {
        self.spare.pop().unwrap_or_default()
    }

    fn column(&mut self, mut cells: Vec<CellWord>) {
        cells.clear();
        self.spare.push(cells);
    }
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

use std::fmt::Write as _;

/// Generates a Python module of `count` functions, each with parameters, a call, a string, and a comment.
fn generated(count: usize) -> String {
    let mut text = String::from("from typing import Any\n\n");
    for each in 0..count {
        let _written: std::fmt::Result = write!(
            text,
            "# f_{each} greets.\ndef f_{each}(name: str) -> str:\n    return f\"hello, {{name}}\"\n\n"
        );
    }
    text
}

/// Reads `text` through the linked Python language's numbered visit, requesting every catalog relation.
fn read(text: &str, tree: &mut FileTree, symbols: &mut Symbols) {
    let linked = ryo_python::linked(QuietKit);
    assert!(
        linked.is_ok(),
        "python language should link cleanly: {:?}",
        linked.err()
    );
    let Ok(linked) = linked else {
        return;
    };
    let mut reader = linked.walk().open();
    let project = EmptyProject::default();
    let all = CatalogService.all();
    let request = VisitRequest {
        request: WalkRequest {
            path: SourcePath::from("generated.py"),
            file: FileId::from(0_u32),
            source: ByteSlice::from(text.as_bytes()),
            naming: LanguageNaming::Detected,
            notes: NoteRequest::Unwanted,
            fields: FieldRequest::Unwanted,
        },
        needs: RelationNeeds(all),
        named: &[],
        project: &project,
    };
    let outcome = reader.visit(request, tree, symbols, &mut |_file, _symbols| {});
    assert!(outcome.is_ok(), "the generated file is read: {outcome:?}");
}

/// Fastest wall-clock duration across `ROUNDS` reads of `text`.
fn timed(text: &str) -> std::time::Duration {
    let mut tree = FileTree::default();
    let mut symbols = Symbols::default();
    std::iter::repeat_with(|| {
        let started = std::time::Instant::now();
        read(text, &mut tree, &mut symbols);
        started.elapsed()
    })
    .take(ROUNDS)
    .min()
    .unwrap_or_default()
}

/// Checks that 4x larger input does not exceed `GROWTH_LIMIT` times the smaller input's wall time.
fn complexity() {
    let small = timed(&generated(SIZE));
    let large = timed(&generated(4 * SIZE));
    assert!(
        large < small * GROWTH_LIMIT,
        "reading four times the file took {large:?} against {small:?}: the reading grows faster than linearly"
    );
}

/// Walks a generated Python file of `functions` functions, requesting every catalog relation: N and 4N.
#[divan::bench(args = [SIZE, 4 * SIZE])]
fn generated_every_relation(bencher: divan::Bencher<'_, '_>, functions: usize) {
    let text = generated(functions);
    let mut tree = FileTree::default();
    let mut symbols = Symbols::default();
    bencher.bench_local(|| read(&text, &mut tree, &mut symbols));
}

/// Fills `Defines` on a generated Python file reusing column buffers across iterations.
#[divan::bench(args = [250_usize, 1_000_usize])]
fn fill(bencher: divan::Bencher<'_, '_>, functions: usize) {
    let text = generated(functions);
    let linked = ryo_python::linked(QuietKit);
    assert!(
        linked.is_ok(),
        "python language should link cleanly: {:?}",
        linked.err()
    );
    let Ok(linked) = linked else {
        return;
    };
    let project = EmptyProject::default();
    let width = CatalogService.kinds(Relation::Defines).len();
    let cols: Box<[ColumnNumber]> = (0..width)
        .map(|idx| ColumnNumber::from(u32::try_from(idx).unwrap_or(u32::MAX)))
        .collect();
    let demand = Demand::Columns(ColumnSet(cols));
    let mut reader = linked.walk().open();
    let mut tree = FileTree::default();
    let mut symbols = Symbols::default();
    let mut sink = BenchSink::default();
    bencher.bench_local(|| {
        let request = VisitRequest {
            request: WalkRequest {
                path: SourcePath::from("generated.py"),
                file: FileId::from(0_u32),
                source: ByteSlice::from(text.as_bytes()),
                naming: LanguageNaming::Detected,
                notes: NoteRequest::Unwanted,
                fields: FieldRequest::Wanted,
            },
            needs: RelationNeeds(&[Relation::Defines]),
            named: &[],
            project: &project,
        };
        let outcome = reader.visit(request, &mut tree, &mut symbols, &mut |file, _symbols| {
            let _answer = file
                .facts
                .fill(Relation::Defines, &demand, file.fact_words, &mut sink);
        });
        assert!(outcome.is_ok(), "fill benchmark failed: {outcome:?}");
    });
}

/// Walks a pinned real-world fixture file loaded from `tests/fixtures/allocation/bindings.py`.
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
    let mut tree = FileTree::default();
    let mut symbols = Symbols::default();
    bencher.bench_local(|| read(&text, &mut tree, &mut symbols));
}
