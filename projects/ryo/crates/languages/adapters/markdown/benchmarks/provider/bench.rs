//! markdown's workloads and the growth of its reading: a generated document and pinned real-world
//! corpus files, every relation asked, through the linked language.

use ryo_language::{
    ByteSlice, Catalog as _, CatalogService, CellWord, ColumnNumber, ColumnSet, Coverage, Demand,
    FactAnswer, FieldRequest, FileId, FilePath, FileProject, FileTree, Instruments,
    LanguageConnection, LanguageNaming, MeasurementCount, NoteRequest, NumberedReader,
    ObservedEntries, ObservedEntryState, OutcomeName, PointName, ProjectSearchScope, Relation,
    RelationNeeds, SourcePath, Symbols, TableFill, VisitRequest, WalkRequest,
};
use std::fmt::Write as _;
use std::path::Path;

/// How many sections the generated document the growth check starts from has.
const SIZE: usize = 2_500;

/// The growth of the time for four times the input beyond which the reading is not linear enough: four is linear, sixteen quadratic.
const GROWTH_LIMIT: u32 = 5;

/// How many times the growth check reads each input: it compares the fastest read of each size.
const ROUNDS: usize = 5;

/// The argument `cargo bench` passes to a bench and `cargo test` does not: the growth check times the reading, so only the timing run makes it.
const BENCH_FLAG: &str = "--bench";

/// Quiet `Instruments` implementation for benchmark measurements.
#[derive(Clone, Copy, Debug, Default)]
struct QuietKit;

impl Instruments for QuietKit {
    type Start = ();

    fn enter(&self, _point: PointName) {}

    fn leave(&self, _start: Self::Start, _counts: &[MeasurementCount]) {}

    fn outcome(&self, _point: PointName, _outcome: OutcomeName) {}
}

/// Empty `FileProject` for per-file benchmark walks.
#[derive(Debug, Default)]
struct EmptyProject {
    /// Default undeclared search scope.
    scope: ProjectSearchScope,
}

impl FileProject for EmptyProject {
    fn entry(&self, _path: &Path) -> ObservedEntryState {
        ObservedEntryState::Missing
    }

    fn entries(&self, _paths: &[FilePath]) -> ObservedEntries {
        ObservedEntries::default()
    }

    fn search_scope(&self) -> &ProjectSearchScope {
        &self.scope
    }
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

/// Builds a full-column demand for `count` columns.
fn all_columns(count: usize) -> Demand {
    let cols: Vec<ColumnNumber> = (0..count)
        .map(|idx| ColumnNumber::from(u32::try_from(idx).unwrap_or(u32::MAX)))
        .collect();
    Demand::Columns(ColumnSet(cols.into_boxed_slice()))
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

/// A document of the shape a README has, `count` sections long, each with a heading, prose with
/// emphasis, code and a link, a nested list, a fenced block, a quote, a table, and a footnote.
fn generated(count: usize) -> String {
    let mut text = String::from("---\ntitle: generated\n---\n<!-- generated for the bench -->\n");
    for each in 0..count {
        let written = write!(
            text,
            "\n## Section {each}\n\nSome *prose* with `code_{each}` and a [link](https://example.com/{each}).\n\n- one\n  - two [^n{each}]\n- [x] three\n\n```rust\nfn f{each}() {{}}\n```\n\n> a quote\n\n| a | b |\n|---|---|\n| {each} | x |\n\n[^n{each}]: a note\n",
        );
        assert_eq!(written, Ok(()), "writing to a String cannot fail");
    }
    text
}

/// Returns all non-tree catalog relations answered by `linked` paired with their prebuilt full-column demands.
fn answered_demands(linked: &LanguageConnection) -> (Vec<Relation>, Vec<Demand>) {
    let walk = linked.walk();
    let relations: Vec<Relation> = CatalogService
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
        .collect();
    let demands = relations
        .iter()
        .map(|rel| all_columns(CatalogService.kinds(*rel).len()))
        .collect();
    (relations, demands)
}

/// Precomputed relation workload reused across benchmark iterations.
struct BenchWorkload<'a> {
    /// Catalog relations answered by the Markdown walk.
    answered: &'a [Relation],
    /// Full-column demands matching `answered` position-for-position.
    demands: &'a [Demand],
}

/// Reads `text` at `path` through the reused `reader`, filling every answered catalog relation.
fn read<R>(
    reader: &mut R,
    workload: &BenchWorkload<'_>,
    path: &str,
    text: &str,
    tree: &mut FileTree,
    symbols: &mut Symbols,
    out: &mut BenchSink,
) where
    R: NumberedReader + ?Sized,
{
    let project = EmptyProject::default();
    let walk_req = WalkRequest {
        path: SourcePath::from(path),
        file: FileId::from(0_u32),
        source: ByteSlice::from(text.as_bytes()),
        naming: LanguageNaming::Detected,
        notes: NoteRequest::Unwanted,
        fields: FieldRequest::Unwanted,
    };
    let visit = VisitRequest {
        request: walk_req,
        needs: RelationNeeds(workload.answered),
        named: &[],
        project: &project,
    };
    let mut rows_total = 0_usize;
    let result = reader.visit(visit, tree, symbols, &mut |file, _syms| {
        for (&rel, demand) in workload.answered.iter().zip(workload.demands.iter()) {
            out.recycle();
            let answer = file.facts.fill(rel, demand, file.fact_words, out);
            assert!(
                !matches!(answer, FactAnswer::Refused(_)),
                "benchmark fill unexpectedly refused {rel:?}: {answer:?}"
            );
            rows_total += out.columns.first().map_or(0, Vec::len);
        }
    });
    assert!(result.is_ok(), "benchmark walk failed: {result:?}");
    let _rows = std::hint::black_box(rows_total);
}

/// How long reading `text` takes at the fastest of `ROUNDS` reads.
fn timed(text: &str) -> std::time::Duration {
    let linked_result = ryo_markdown::linked(QuietKit);
    assert!(
        linked_result.is_ok(),
        "ryo_markdown::linked failed: {:?}",
        linked_result.as_ref().err()
    );
    let Ok(linked) = linked_result else {
        return std::time::Duration::ZERO;
    };
    let (answered, demands) = answered_demands(&linked);
    let workload = BenchWorkload {
        answered: &answered,
        demands: &demands,
    };
    let mut reader = linked.walk().open();
    let (mut tree, mut symbols, mut out) = (
        FileTree::default(),
        Symbols::default(),
        BenchSink::default(),
    );
    std::iter::repeat_with(|| {
        let started = std::time::Instant::now();
        read(
            &mut *reader,
            &workload,
            "README.md",
            text,
            &mut tree,
            &mut symbols,
            &mut out,
        );
        started.elapsed()
    })
    .take(ROUNDS)
    .min()
    .unwrap_or_default()
}

/// Reads generated documents of `SIZE` and of four times `SIZE` sections and fails when the larger takes more than `GROWTH_LIMIT` times the smaller.
fn complexity() {
    let small = timed(&generated(SIZE));
    let large = timed(&generated(4 * SIZE));
    assert!(
        large < small * GROWTH_LIMIT,
        "reading four times the document took {large:?} against {small:?}: the reading grows faster than linearly"
    );
}

/// Reads a generated document of `sections` sections, every answered catalog relation asked for: N and 4N.
#[divan::bench(args = [SIZE, 4 * SIZE])]
fn generated_every_relation(bencher: divan::Bencher<'_, '_>, sections: usize) {
    let text = generated(sections);
    let linked_result = ryo_markdown::linked(QuietKit);
    assert!(
        linked_result.is_ok(),
        "ryo_markdown::linked failed: {:?}",
        linked_result.as_ref().err()
    );
    let Ok(linked) = linked_result else {
        return;
    };
    let (answered, demands) = answered_demands(&linked);
    let workload = BenchWorkload {
        answered: &answered,
        demands: &demands,
    };
    let mut reader = linked.walk().open();
    let (mut tree, mut symbols, mut out) = (
        FileTree::default(),
        Symbols::default(),
        BenchSink::default(),
    );
    bencher.bench_local(|| {
        read(
            &mut *reader,
            &workload,
            "README.md",
            &text,
            &mut tree,
            &mut symbols,
            &mut out,
        );
    });
}

/// Pinned real-world Markdown corpus files loaded from `tests/fixtures/corpus`.
const CORPUS_FILES: &[(&str, &str)] = &[
    (
        "idiomatic_ARCHITECTURE.md",
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/corpus/idiomatic_ARCHITECTURE.md"
        )),
    ),
    (
        "ruff_CONTRIBUTING.md",
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/corpus/ruff_CONTRIBUTING.md"
        )),
    ),
    (
        "ruff_README.md",
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/corpus/ruff_README.md"
        )),
    ),
    (
        "ruff_changelogs_0.9.x.md",
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/corpus/ruff_changelogs_0.9.x.md"
        )),
    ),
    (
        "ruff_docs_configuration.md",
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/corpus/ruff_docs_configuration.md"
        )),
    ),
    (
        "ruff_docs_faq.md",
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/corpus/ruff_docs_faq.md"
        )),
    ),
    (
        "ruff_docs_formatter.md",
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/corpus/ruff_docs_formatter.md"
        )),
    ),
    (
        "ruff_docs_linter.md",
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/corpus/ruff_docs_linter.md"
        )),
    ),
    (
        "ryo_README.md",
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/corpus/ryo_README.md"
        )),
    ),
    (
        "ryo_language-contract.md",
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/corpus/ryo_language-contract.md"
        )),
    ),
    (
        "ryo_toml_README.md",
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/corpus/ryo_toml_README.md"
        )),
    ),
];

/// Replays all pinned real-world Markdown files from `tests/fixtures/corpus` through the linked
/// language, asking for every answered catalog relation.
#[divan::bench]
fn corpus_every_relation(bencher: divan::Bencher<'_, '_>) {
    let linked_result = ryo_markdown::linked(QuietKit);
    assert!(
        linked_result.is_ok(),
        "ryo_markdown::linked failed: {:?}",
        linked_result.as_ref().err()
    );
    let Ok(linked) = linked_result else {
        return;
    };
    let (answered, demands) = answered_demands(&linked);
    let workload = BenchWorkload {
        answered: &answered,
        demands: &demands,
    };
    let mut reader = linked.walk().open();
    let (mut tree, mut symbols, mut out) = (
        FileTree::default(),
        Symbols::default(),
        BenchSink::default(),
    );
    bencher.bench_local(|| {
        for &(name, text) in CORPUS_FILES {
            read(
                &mut *reader,
                &workload,
                name,
                text,
                &mut tree,
                &mut symbols,
                &mut out,
            );
        }
    });
}
