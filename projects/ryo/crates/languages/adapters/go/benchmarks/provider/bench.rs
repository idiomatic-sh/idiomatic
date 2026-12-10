//! go's workloads and the growth of its reading: a generated file and pinned real-world corpus
//! files, every relation asked, through the linked language.

use ryo_language::{
    ByteSlice, Catalog as _, CatalogService, CellWord, ColumnNumber, ColumnSet, Coverage, Demand,
    FactAnswer, FieldRequest, FileId, FilePath, FileProject, FileTree, Instruments,
    LanguageConnection, LanguageNaming, MeasurementCount, NoteRequest, NumberedReader,
    ObservedEntries, ObservedEntryState, OutcomeName, PointName, ProjectSearchScope, Relation,
    RelationNeeds, SourcePath, Symbols, TableFill, VisitRequest, WalkRequest,
};
use std::fmt::Write as _;
use std::path::Path;

/// How many functions the generated file the growth check starts from declares.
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

/// A file of `count` functions, each with a parameter, a call, a string and a comment.
fn generated(count: usize) -> String {
    let mut text = String::from("package generated\n\nimport \"fmt\"\n\n");
    for each in 0..count {
        let written = write!(
            text,
            "// f{each} greets.\nfunc f{each}(name string) string {{\n\treturn fmt.Sprintf(\"hello, %s\", name)\n}}\n\n"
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
    /// Catalog relations answered by the Go walk.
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

/// How long reading `text` takes at the fastest of `ROUNDS` reads: the fastest is the read the rest of the machine slowed
/// least, so one disturbed read never decides the growth check.
fn timed(text: &str) -> std::time::Duration {
    let linked_result = ryo_go::linked(QuietKit);
    assert!(
        linked_result.is_ok(),
        "ryo_go::linked failed: {:?}",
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
            "generated.go",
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

/// Reads generated files of `SIZE` and of four times `SIZE` functions and fails when the larger takes more than `GROWTH_LIMIT` times the
/// smaller.
fn complexity() {
    let small = timed(&generated(SIZE));
    let large = timed(&generated(4 * SIZE));
    assert!(
        large < small * GROWTH_LIMIT,
        "reading four times the file took {large:?} against {small:?}: the reading grows faster than linearly"
    );
}

/// Reads a generated file of `functions` functions, every relation of the catalog asked for: N and 4N.
#[divan::bench(args = [SIZE, 4 * SIZE])]
fn generated_every_relation(bencher: divan::Bencher<'_, '_>, functions: usize) {
    let text = generated(functions);
    let linked_result = ryo_go::linked(QuietKit);
    assert!(
        linked_result.is_ok(),
        "ryo_go::linked failed: {:?}",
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
            "generated.go",
            &text,
            &mut tree,
            &mut symbols,
            &mut out,
        );
    });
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

/// Replays all pinned real-world Go files from `tests/fixtures/corpus` through the linked
/// language, asking for every answered catalog relation.
#[divan::bench]
fn corpus_every_relation(bencher: divan::Bencher<'_, '_>) {
    let linked_result = ryo_go::linked(QuietKit);
    assert!(
        linked_result.is_ok(),
        "ryo_go::linked failed: {:?}",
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
