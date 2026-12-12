//! Divan microbenchmarks for `idiomatic-sh-ryo-sdk` (`Linter::new`, cold/warm `Linter::lint`,
//! and `query::validate`).

#![expect(
    clippy::expect_used,
    reason = "benchmark setup fails fast when synthetic fixture queries or inputs fail to build"
)]

use divan::{Bencher, black_box};
use ryo::query::{
    CaseSource, ClosedInventory, Corpus, ExecutablePermission, FilePath, GivenProjectInventory,
    InstrumentsOff, LanguageRegistrations, Linter, NamedQuery, ProjectAuthorityInputs,
    ProjectSearchScope, QueryApplicability, QueryRequest, QueryText, RepositorySource, RuleId,
    RyoQlQuery, SourceLanguage, SourceText, ValidateRequest, Validator, WorkerPool, WrittenText,
    cache,
};
use std::collections::BTreeMap;
use std::path::PathBuf;

/// Query used across SDK benchmarks.
const FILES_QUERY: &str =
    "let f = select path from \"filesystem.file\";\nemit f subject \"path\" key(\"path\");";

/// Builds a synthetic `QueryRequest` with `file_count` in-memory files.
fn sample_request(file_count: usize) -> QueryRequest {
    let query = RyoQlQuery::try_from(QueryText::from(String::from(FILES_QUERY))).expect("query");
    let id = RuleId::try_from(WrittenText::from(String::from("list-files"))).expect("rule id");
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
    let sources = (0_usize..file_count)
        .map(|idx| CaseSource {
            path: FilePath::from(format!("src/file_{idx:03}.txt")),
            text: SourceText::from(format!("line {idx}\n")),
            executable: ExecutablePermission::PosixNotExecutable,
        })
        .collect();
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
        black_box(Linter::new(
            LanguageRegistrations::default(),
            WorkerPool::current_thread(InstrumentsOff),
            cache::off(),
        ))
    });
}

/// Benchmarks cold in-memory `Linter::lint` over 16 files.
#[divan::bench]
fn linter_lint_cold_16_files(bencher: Bencher<'_, '_>) {
    let linter = Linter::new(
        LanguageRegistrations::default(),
        WorkerPool::current_thread(InstrumentsOff),
        cache::off(),
    );
    let request = sample_request(16_usize);
    let _warm = linter.lint(vec![request.clone()]);
    bencher.bench_local(|| black_box(linter.lint(vec![request.clone()])));
}

/// Benchmarks warm `cache::memory()` hit replay over 16 files.
#[divan::bench]
fn linter_lint_warm_memory_16_files(bencher: Bencher<'_, '_>) {
    let linter = Linter::new(
        LanguageRegistrations::default(),
        WorkerPool::current_thread(InstrumentsOff),
        cache::memory(),
    );
    let request = sample_request(16_usize);
    let _warm = linter.lint(vec![request.clone()]);
    bencher.bench_local(|| black_box(linter.lint(vec![request.clone()])));
}

/// Benchmarks single-query validation via `Validator::validate`.
#[divan::bench]
fn query_validate_files(bencher: Bencher<'_, '_>) {
    let validator = Validator::new(LanguageRegistrations::<InstrumentsOff>::default());
    let query = RyoQlQuery::try_from(QueryText::from(String::from(FILES_QUERY))).expect("query");
    bencher.bench_local(|| {
        black_box(validator.validate(ValidateRequest {
            text: query.clone(),
            hosted: Vec::new(),
            observations: Vec::new(),
            named: Vec::new(),
        }))
    });
}

use ryo::query::report::{self, RoundTally, SessionReportPort as _};
use ryo_replay::{
    Capture, ComponentKit, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase,
    ReplayError, Suite,
};
use ryo_table::Count;

/// Write a bounded session history that has already received two rounds.
struct ReportReplay;

impl ReplayCase<RecordingKit> for ReportReplay {
    const OPERATION: OperationId = OperationId::new("sdk.report.write");
    type Prepared = report::CheckSessionLineReport<ComponentKit>;
    type Expected = Vec<u8>;
    type Output<'a> = std::io::Result<Vec<u8>>;

    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let report = report::check_session_line_with(kit.at_point("sdk.report.write"));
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
            prepared: report,
            expected: capture.file("report.expected")?.to_vec(),
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let mut bytes = Vec::new();
        state.write(&mut bytes)?;
        Ok(bytes)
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
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let mut suite = Suite::from_env(std::io::stdout())?;
    suite.run::<ReportReplay>(&Capture::manifest(&dir.join("report")))?;
    suite.finish()
}

fn main() -> std::io::Result<()> {
    if let Some("--case" | "--list" | "--samples") = std::env::args().nth(1).as_deref() {
        replay().map_err(std::io::Error::other)
    } else {
        divan::main();
        Ok(())
    }
}
