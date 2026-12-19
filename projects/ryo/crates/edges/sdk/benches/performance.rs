//! Divan microbenchmarks for `idiomatic-sh-ryo-sdk` (`Linter::new`, cold/warm `Linter::lint`,
//! and `query::validate`).

#![expect(
    clippy::expect_used,
    reason = "benchmark setup fails fast when synthetic fixture queries or inputs fail to build"
)]
use divan::{self, Bencher};
use instrumentation::Off;
use ryo::query::cache::{CachePersistence, Kept, KeptEntry, KeptKey, KeptRecord, KeptScope};
use ryo::query::report::{
    ReportEntryServicePort, RoundTally, SessionLineWriter, SessionReportBytes,
};
use ryo::query::{
    CacheAdapter, CaseSource, Cell, ClosedInventory, ColumnName, Corpus, EmittedColumn, EmittedRow,
    ExecutablePermission, FilePath, GivenProjectInventory, Heading, LanguageRegistrations, Linter,
    MemoryBudget, NamedQuery, Place, ProjectAuthorityInputs, ProjectSearchScope,
    QueryApplicability, QueryError, QueryReport, QueryRequest, QueryTextSchema, ReportAdapter,
    RepositorySource, RowKey, RowLimit, RuleId, RuleIdSchema, RunEntryServicePort, RunReport,
    RunRequest, Runner, RyoQlQuery, Slot, SourceLanguage, SourceText, TabularRow, ValidateReport,
    ValidateRequest, Validator, WorkerPool,
};
use ryo_replay::{
    Capture, ComponentKit, Counterexample, OperationId, OracleChecks, Preparation, RecordingKit,
    ReplayCase, ReplayError, Suite,
};
use ryo_table::table::types::Count;
use std::collections::BTreeMap;
use std::io::{Error as IoError, Result as IoResult};
use std::path::{Path, PathBuf};
use tempfile::TempDir;

/// Query used across SDK benchmarks.
const FILES_QUERY: &str =
    "let f = select path from \"filesystem.file\";\nemit f subject \"path\" key(\"path\");";

/// Builds a synthetic `QueryRequest` with `file_count` in-memory files.
fn sample_request(file_count: usize) -> QueryRequest {
    let sources = (0_usize..file_count)
        .map(|idx| CaseSource {
            path: FilePath::from(format!("src/file_{idx:03}.txt")),
            text: SourceText::from(format!("line {idx}\n")),
            executable: ExecutablePermission::PosixNotExecutable,
        })
        .collect();
    request_from_sources(sources)
}

/// Send supplied in-memory sources through the same public query as the Divan benches.
fn request_from_sources(sources: Vec<CaseSource>) -> QueryRequest {
    let query =
        RyoQlQuery::try_from(QueryTextSchema::from(String::from(FILES_QUERY))).expect("query");
    let id = RuleId::try_from(RuleIdSchema::from(String::from("list-files"))).expect("rule id");
    let mut rules = BTreeMap::new();
    let _old = rules.insert(
        id,
        NamedQuery {
            query,
            applicability: QueryApplicability::Always,
            parameters: BTreeMap::new(),
            include: Vec::new(),
            exclude: Vec::new(),
            observations: Vec::new(),
        },
    );
    QueryRequest {
        project_inputs: ProjectAuthorityInputs {
            repository: RepositorySource::FromCorpus,
            inventory: ClosedInventory::FromCorpus,
        },
        given_project_inventory: GivenProjectInventory::default(),
        source_language: SourceLanguage::Recognized,
        root: PathBuf::from("/bench-repo"),
        project_search_scope: ProjectSearchScope::Undeclared,
        rules,
        files: Vec::new(),
        hosted: Vec::new(),
        corpus: Corpus::Given(sources),
        beside: Vec::new(),
    }
}

/// Benchmarks constructing a silent `Linter` via `Linter::new`.
#[divan::bench]
fn linter_new_composition(bencher: Bencher<'_, '_>) {
    bencher.bench(|| {
        divan::black_box(Linter::new(
            LanguageRegistrations::instrumented(Off),
            WorkerPool::current_thread(Off),
            CacheAdapter::off(),
        ))
    });
}

/// Benchmarks cold in-memory `Linter::lint` over 16 files.
#[divan::bench]
fn linter_lint_cold_16_files(bencher: Bencher<'_, '_>) {
    let linter = Linter::new(
        LanguageRegistrations::instrumented(Off),
        WorkerPool::current_thread(Off),
        CacheAdapter::off(),
    );
    let request = sample_request(16_usize);
    let warm = linter.lint(vec![request.clone()]);
    assert!(warm.iter().all(Result::is_ok), "warm-up lint must succeed");
    bencher.bench_local(|| divan::black_box(linter.lint(vec![request.clone()])));
}

/// Benchmarks warm `CacheAdapter::memory()` hit replay over 16 files.
#[divan::bench]
fn linter_lint_warm_memory_16_files(bencher: Bencher<'_, '_>) {
    let linter = Linter::new(
        LanguageRegistrations::instrumented(Off),
        WorkerPool::current_thread(Off),
        CacheAdapter::memory(),
    );
    let request = sample_request(16_usize);
    let warm = linter.lint(vec![request.clone()]);
    assert!(
        warm.iter().all(Result::is_ok),
        "warm-up memory lint must succeed"
    );
    bencher.bench_local(|| divan::black_box(linter.lint(vec![request.clone()])));
}

/// Benchmarks single-query validation via `Validator::validate`.
#[divan::bench]
fn query_validate_files(bencher: Bencher<'_, '_>) {
    let validator = Validator::new(LanguageRegistrations::instrumented(Off));
    let query =
        RyoQlQuery::try_from(QueryTextSchema::from(String::from(FILES_QUERY))).expect("query");
    bencher.bench_local(|| {
        divan::black_box(validator.validate(ValidateRequest {
            text: query.clone(),
            hosted: Vec::new(),
            observations: Vec::new(),
            named: Vec::new(),
        }))
    });
}

/// Write a bounded session history that has already received two rounds.
struct ReportReplay;

impl<R: ReportEntryServicePort + 'static, W: ReportEntryServicePort + 'static>
    ReplayCase<RecordingKit, ReportAdapter<R, SessionLineWriter<W>>> for ReportReplay
{
    const OPERATION: OperationId = OperationId::new("sdk.report.write");
    type Prepared = SessionLineWriter<W>;
    type Expected = Vec<u8>;
    type Output<'a> = IoResult<Vec<u8>>;

    fn prepare(
        capture: &Capture,
        kit: ReportAdapter<R, SessionLineWriter<W>>,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let report = kit;
        let data = str::from_utf8(capture.file("rounds.tsv")?)
            .map_err(|err| ReplayError::new(err.to_string()))?;
        for line in data.lines() {
            let fields = line
                .split('\t')
                .map(str::parse::<usize>)
                .collect::<Result<Vec<_>, _>>()
                .map_err(|err| ReplayError::new(err.to_string()))?;
            let &[calls, requests, files, productive, reused] = fields.as_slice() else {
                return Err(ReplayError::new("expected five tally fields"));
            };
            report.round(&RoundTally {
                calls: Count::from(calls),
                requests: Count::from(requests),
                files: Count::from(files),
                productive: Count::from(productive),
                reused_binding_entries: Count::from(reused),
                ..RoundTally::default()
            });
        }
        Ok(Preparation {
            prepared: report.into_writer(),
            expected: capture.file("report.expected")?.to_vec(),
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let mut bytes = SessionReportBytes::default();
        state.write(&mut bytes)?;
        Ok(bytes.0)
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check(
            "session-report-bytes",
            actual.map_err(ReplayError::from).and_then(|bytes| {
                if bytes == *expected {
                    Ok(())
                } else {
                    Err(ReplayError::new(format!(
                        "unexpected report output {}",
                        String::from_utf8_lossy(&bytes)
                    )))
                }
            }),
        );
    }
}

/// Run replay selectors independently of generated Divan growth workloads.
fn replay() -> Result<(), ReplayError> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let mut suite = Suite::from_env(std::io::stdout())?;
    suite.run::<ValidationReplay>(&Capture::manifest(&dir.join("validate")))?;
    suite.run::<CacheReplay>(&Capture::manifest(&dir.join("cache")))?;
    suite.run::<LintReplay>(&Capture::manifest(&dir.join("lint")))?;
    suite.run_with::<RunReplay, _>(Capture::manifest(&dir.join("run")), |kit| {
        let recorder = kit.at_point("sdk.run.dispatch");
        Runner::instrumented(
            LanguageRegistrations::instrumented(recorder.clone()),
            WorkerPool::current_thread(recorder),
            MemoryBudget::Unbounded,
        )
    })?;
    suite.run_with::<ReportReplay, _>(Capture::manifest(&dir.join("report")), |kit| {
        ReportAdapter::check_session_line_with(kit.at_point("sdk.report.write"))
    })?;
    suite.finish()
}

fn main() -> IoResult<()> {
    if ryo_replay::selected_from_args(std::env::args_os().skip(1)) {
        replay().map_err(IoError::other)
    } else {
        divan::main();
        Ok(())
    }
}

/// Query validation through the public SDK using the production workflow.
struct ValidationReplay;
impl ReplayCase<RecordingKit> for ValidationReplay {
    const OPERATION: OperationId = OperationId::new("sdk.validate.dispatch");
    type Prepared = (ComponentKit, Option<ValidateRequest>);
    type Expected = Vec<u8>;
    type Output<'a> = Result<ValidateReport, ReplayError>;
    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let source = String::from_utf8(capture.file("query.ryoql")?.to_vec())
            .map_err(|error| ReplayError::new(error.to_string()))?;
        let text = RyoQlQuery::try_from(QueryTextSchema::from(source))
            .map_err(|error| ReplayError::new(error.to_string()))?;
        Ok(Preparation {
            prepared: (
                kit.at_point("sdk.validate.dispatch"),
                Some(ValidateRequest {
                    text,
                    hosted: Vec::new(),
                    observations: Vec::new(),
                    named: Vec::new(),
                }),
            ),
            expected: capture.file("verdict.expected")?.to_vec(),
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        // The replay uses the selected production point's inclusive clock, excluding construction.
        let validator =
            Validator::instrumented(LanguageRegistrations::instrumented(state.0.clone()));
        let request = state
            .1
            .take()
            .ok_or_else(|| ReplayError::new("validation request already consumed"))?;
        validator
            .validate(request)
            .map_err(|error| ReplayError::new(error.to_string()))
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check(
            "validation-verdict",
            actual.and_then(|report| {
                let relations = report
                    .relations
                    .iter()
                    .map(AsRef::as_ref)
                    .collect::<Vec<_>>()
                    .join(",");
                let operators = report
                    .operators
                    .iter()
                    .map(|&name| <&str>::from(Validator::operator_word(name)))
                    .collect::<Vec<_>>()
                    .join(",");
                let found = format!("{}\t{relations}\t{operators}\n", u64::from(report.steps));
                if found.as_bytes() == expected {
                    Ok(())
                } else {
                    Err(ReplayError::new(format!(
                        "unexpected validation verdict {found}"
                    )))
                }
            }),
        );
    }
}

/// Measure construction alone. Independently exercise the returned store after the selected clock closes.
struct CacheReplay;
impl ReplayCase<RecordingKit> for CacheReplay {
    const OPERATION: OperationId = OperationId::new("sdk.cache.memory");
    type Prepared = (ComponentKit, Vec<Kept>);
    type Expected = Vec<u8>;
    type Output<'a> = Result<Vec<u8>, ReplayError>;
    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let data = str::from_utf8(capture.file("updates.txt")?)
            .map_err(|error| ReplayError::new(error.to_string()))?;
        let mut updates = Vec::new();
        for line in data.lines() {
            let Some((&tag, record)) = line.as_bytes().split_first() else {
                return Err(ReplayError::new("missing scope tag"));
            };
            updates.push(Kept {
                scopes: vec![KeptEntry {
                    key: KeptKey([tag; 16]),
                    scope: KeptScope {
                        whole: KeptRecord::from(record.to_vec()),
                    },
                }],
            });
        }
        Ok(Preparation {
            prepared: (kit.at_point("sdk.cache.memory"), updates),
            expected: capture.file("reads.expected")?.to_vec(),
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let store = CacheAdapter::memory_with(state.0.clone());
        let read = || {
            store
                .read()
                .map_err(|error| ReplayError::new(error.to_string()))
        };
        if store.persistence() != CachePersistence::Active || !read()?.scopes.is_empty() {
            return Err(ReplayError::new(
                "new memory cache must be active and empty",
            ));
        }
        let mut observed = Vec::new();
        for update in &state.1 {
            store
                .keep(update)
                .map_err(|error| ReplayError::new(error.to_string()))?;
            let snapshot = read()?;
            for entry in snapshot.scopes {
                let [tag, ..] = entry.key.0;
                if entry.key.0 != [tag; 16] {
                    return Err(ReplayError::new("scope key changed"));
                }
                observed.push(tag);
                observed.extend_from_slice(&entry.scope.whole.0);
                observed.push(b';');
            }
            observed.push(b'\n');
        }
        Ok(observed)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check(
            "initial-and-replaced-records",
            actual.and_then(|bytes| {
                if &bytes == expected {
                    Ok(())
                } else {
                    Err(ReplayError::new("cache snapshots differ"))
                }
            }),
        );
    }
}

/// Exercise the public lint entry, including the injected session and round guard.
struct LintReplay;

impl Counterexample<LintReplay> for QueryReport {
    fn change(&mut self) -> Result<(), ReplayError> {
        let row = self
            .rows
            .first_mut()
            .ok_or_else(|| ReplayError::new("empty lint report"))?;
        let column = row
            .columns
            .first_mut()
            .ok_or_else(|| ReplayError::new("missing lint path column"))?;
        let mut name = column.name.as_ref().to_owned();
        Counterexample::<LintReplay>::change(&mut name)?;
        column.name = ColumnName::from(name);
        Ok(())
    }
}

impl ReplayCase<RecordingKit> for LintReplay {
    const OPERATION: OperationId = OperationId::new("sdk.linter.lint");
    type Prepared = (ComponentKit, Vec<QueryRequest>);
    type Expected = QueryReport;
    type Output<'a> = Vec<Result<QueryReport, QueryError>>;
    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let input = std::str::from_utf8(capture.file("files.tsv")?)
            .map_err(|error| ReplayError::new(error.to_string()))?;
        let mut sources = Vec::new();
        for line in input.lines() {
            let (path, text) = line
                .split_once('\t')
                .ok_or_else(|| ReplayError::new("expected path and source"))?;
            sources.push(CaseSource {
                path: FilePath::from(path.to_owned()),
                text: SourceText::from(text.to_owned()),
                executable: ExecutablePermission::PosixNotExecutable,
            });
        }
        let paths = std::str::from_utf8(capture.file("paths.expected")?)
            .map_err(|error| ReplayError::new(error.to_string()))?;
        let rule = RuleId::try_from(RuleIdSchema::from(String::from("list-files")))
            .map_err(|error| ReplayError::new(error.to_string()))?;
        let mut expected = QueryReport::default();
        for path in paths.lines() {
            let value = Slot::Value(Cell::File(FilePath::from(path.to_owned())));
            expected.rows.push(EmittedRow {
                rule: rule.clone(),
                subject: value.clone(),
                key: RowKey(vec![value.clone()]),
                place: Place::Missing,
                columns: vec![EmittedColumn {
                    name: ColumnName::from(String::from("path")),
                    value,
                }],
            });
        }
        if expected.rows.is_empty() {
            return Err(ReplayError::new("expected at least one file"));
        }
        Ok(Preparation {
            prepared: (
                kit.at_point("sdk.linter.lint"),
                vec![request_from_sources(sources)],
            ),
            expected,
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        // The replay uses the selected production point's inclusive clock, excluding construction.
        let linter = Linter::instrumented(
            LanguageRegistrations::instrumented(state.0.clone()),
            WorkerPool::current_thread(Off),
            CacheAdapter::off(),
            ReportAdapter::off(),
        );
        linter.lint(std::mem::take(&mut state.1))
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check(
            "complete-file-report",
            match actual.as_slice() {
                [Ok(report)] if report == expected => Ok(()),
                _ => Err(ReplayError::new(format!(
                    "unexpected lint reports {actual:?}"
                ))),
            },
        );
    }
}

/// Execute the public tabular entry over a real private repository.
struct RunReplay;

impl Counterexample<RunReplay> for RunReport {
    fn change(&mut self) -> Result<(), ReplayError> {
        let row = self
            .rows
            .first_mut()
            .ok_or_else(|| ReplayError::new("missing tabular row"))?;
        let path = row
            .cells
            .first_mut()
            .ok_or_else(|| ReplayError::new("missing tabular column"))?;
        *path = Slot::Nothing;
        Ok(())
    }
}

impl<R: RunEntryServicePort + 'static> ReplayCase<RecordingKit, Runner<R>> for RunReplay {
    const OPERATION: OperationId = OperationId::new("sdk.run.dispatch");
    type Prepared = (Runner<R>, TempDir, Option<RunRequest>);
    type Expected = RunReport;
    type Output<'a> = Result<RunReport, ReplayError>;

    fn prepare(
        capture: &Capture,
        kit: Runner<R>,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let repository = tempfile::tempdir()?;
        std::fs::write(
            repository.path().join("sample.txt"),
            capture.file("sample.txt")?,
        )?;
        let text = String::from_utf8(capture.file("query.ryoql")?.to_vec())
            .map_err(|error| ReplayError::new(error.to_string()))?;
        let query = RyoQlQuery::try_from(QueryTextSchema::from(text))
            .map_err(|error| ReplayError::new(error.to_string()))?;
        let request = RunRequest {
            root: repository.path().to_path_buf(),
            queries: vec![query],
            limit: RowLimit::default(),
        };
        let path = std::str::from_utf8(capture.file("path.expected")?)
            .map_err(|error| ReplayError::new(error.to_string()))?
            .trim_end();
        let expected = RunReport {
            columns: vec![
                Heading::from("path"),
                Heading::from("line"),
                Heading::from("column"),
            ],
            rows: vec![TabularRow {
                cells: vec![
                    Slot::Value(Cell::File(FilePath::from(path.to_owned()))),
                    Slot::Nothing,
                    Slot::Nothing,
                ],
            }],
            total: 1_usize.into(),
            shown: 1_usize.into(),
            ..RunReport::default()
        };
        Ok(Preparation {
            prepared: (kit, repository, Some(request)),
            expected,
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let request = state
            .2
            .take()
            .ok_or_else(|| ReplayError::new("run request already consumed"))?;
        state
            .0
            .run(request)
            .map_err(|error| ReplayError::new(error.to_string()))
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check(
            "complete-tabular-report",
            actual.and_then(|report| {
                if &report == expected {
                    Ok(())
                } else {
                    Err(ReplayError::new(format!("unexpected table {report:?}")))
                }
            }),
        );
    }
}
