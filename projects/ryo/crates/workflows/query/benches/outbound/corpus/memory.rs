//! Replay the `corpus/memory` outbound adapter across all four corpora and provide shared corpus
//! fixture helpers.
use crate::fixtures;
use crate::fixtures::{ObservedFile, ReplayProgramsLoad};
use instrumentation::{Instruments, MeasurementCount, OutcomeName, PointName};
use ryo_language::author::types::{
    Bytes, FilePath, GivenProjectInventory, ObservedEntryState, ProjectSearchScope,
};
use ryo_plan::lower::errors::WrittenText;
use ryo_plan::lower::schema::RuleId;
use ryo_query::inbound::use_cases::query::interface::QueryUseCase as _;
use ryo_query::inbound::use_cases::query::types::{
    BatchQueryRequest, CacheSelection, CorpusSelection, DiskListing, ExecutableMode, MemoryFile,
    ProjectInventory, ProjectRepository, QueryConfig, QueryCorpus, QueryGlob, QueryLanguage,
    QueryProjectAuthority, QueryProjectScope, QueryReport, QueryRule, RuleApplicability,
    RulePathFilter, SchedulerSelection, SessionReportSelection,
};
use ryo_replay::{
    Capture, ComponentKit, Counterexample, OperationId, OracleChecks, Preparation, RecordingKit,
    ReplayCase, ReplayError,
};
use ryo_ryoql::query_tokens::types::QueryView;
use ryo_ryoql::ryo_ql_syntax::schema::RyoQlQuery;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use tempfile::TempDir;

/// Locate the multi-corpus replay subject directory.
pub(crate) fn subject_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/query")
}

/// Borrow the UTF-8 text of one verified capture file.
pub(crate) fn text<'a>(capture: &'a Capture, name: &str) -> Result<&'a str, ReplayError> {
    str::from_utf8(capture.file(name)?).map_err(|error| ReplayError::new(error.to_string()))
}

/// Filter lines in `expected.capture` starting with `prefix`.
pub(crate) fn expected_lines(capture: &Capture, prefix: &str) -> Result<Vec<String>, ReplayError> {
    Ok(text(capture, "expected.capture")?
        .lines()
        .filter(|line| line.starts_with(prefix))
        .map(str::to_owned)
        .collect())
}

/// Record one exact-row oracle comparison into `checks`.
pub(crate) fn matches_rows(
    checks: &mut OracleChecks,
    name: &'static str,
    wanted: &[String],
    found: &[String],
) {
    checks.check(
        name,
        if wanted == found {
            Ok(())
        } else {
            Err(ReplayError::new(format!(
                "expected [{}], observed [{}]",
                wanted.join(" | "),
                found.join(" | "),
            )))
        },
    );
}

/// One corpus-derived file entry parsed from `corpus.txt`.
#[derive(Clone, Debug)]
pub(crate) struct CorpusFileSpec {
    /// Repository-relative file path.
    pub(crate) path: String,
    /// Repeated line count generating deterministic bytes.
    pub(crate) lines: usize,
    /// Single-line payload repeated `lines` times.
    pub(crate) body_line: String,
}

impl CorpusFileSpec {
    /// Materializes deterministic UTF-8 bytes for this file entry.
    pub(crate) fn bytes(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity((self.body_line.len() + 1) * self.lines);
        for _ in 0..self.lines {
            out.extend_from_slice(self.body_line.as_bytes());
            out.push(b'\n');
        }
        out
    }
}

/// One corpus rule entry parsed from `corpus.txt`.
#[derive(Clone, Debug)]
pub(crate) struct CorpusRuleSpec {
    /// Rule identifier string.
    pub(crate) id: String,
    /// Rule text string (`cross_file` for cross-file, `???` for broken).
    pub(crate) query: String,
}

/// Decoded corpus specification from `corpus.txt`.
#[derive(Clone, Debug)]
pub(crate) struct CorpusFixture {
    /// Replay scenario mode (`warm_cache`, `edit_invalidation`, `refusal`, `cross_file_globs`).
    pub(crate) mode: String,
    /// Include glob patterns.
    pub(crate) globs: Vec<String>,
    /// Exclude glob patterns.
    pub(crate) excludes: Vec<String>,
    /// Rule specifications.
    pub(crate) rules: Vec<CorpusRuleSpec>,
    /// Corpus files.
    pub(crate) files: Vec<CorpusFileSpec>,
    /// Optional edit `(path, new_line_count)` for edit invalidation.
    pub(crate) edit: Option<(String, usize)>,
}

/// Parses `corpus.txt` from a verified [`Capture`].
pub(crate) fn load_corpus(capture: &Capture) -> Result<CorpusFixture, ReplayError> {
    let raw = text(capture, "corpus.txt")?;
    let mut mode = String::new();
    let mut globs = Vec::new();
    let mut excludes = Vec::new();
    let mut rules = Vec::new();
    let mut files = Vec::new();
    let mut edit = None;
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let parts: Vec<&str> = trimmed.split('\t').collect();
        match parts.as_slice() {
            ["MODE", value] => (*value).clone_into(&mut mode),
            ["GLOB", pattern] => globs.push((*pattern).to_owned()),
            ["EXCLUDE", pattern] => excludes.push((*pattern).to_owned()),
            ["RULE", id, query] => rules.push(CorpusRuleSpec {
                id: (*id).to_owned(),
                query: (*query).to_owned(),
            }),
            ["FILE", path, lines, body] => {
                let count = lines
                    .parse::<usize>()
                    .map_err(|err| ReplayError::new(err.to_string()))?;
                files.push(CorpusFileSpec {
                    path: (*path).to_owned(),
                    lines: count,
                    body_line: (*body).to_owned(),
                });
            }
            ["EDIT", path, lines] => {
                let count = lines
                    .parse::<usize>()
                    .map_err(|err| ReplayError::new(err.to_string()))?;
                edit = Some(((*path).to_owned(), count));
            }
            _ => {
                return Err(ReplayError::new(format!(
                    "unrecognized corpus line: {line}"
                )));
            }
        }
    }
    Ok(CorpusFixture {
        mode,
        globs,
        excludes,
        rules,
        files,
        edit,
    })
}

/// Writes `fixture.files` into a temporary directory and returns it.
pub(crate) fn materialize_corpus(fixture: &CorpusFixture) -> Result<TempDir, ReplayError> {
    let dir = TempDir::new().map_err(|err| ReplayError::new(err.to_string()))?;
    for file in &fixture.files {
        let target = dir.path().join(&file.path);
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent).map_err(|err| ReplayError::new(err.to_string()))?;
        }
        std::fs::write(&target, file.bytes()).map_err(|err| ReplayError::new(err.to_string()))?;
    }
    Ok(dir)
}

/// Builds `MemoryFile` entries for in-memory `CorpusSelection::Memory` configurations.
pub(crate) fn memory_corpus_files(fixture: &CorpusFixture) -> Vec<MemoryFile> {
    fixture
        .files
        .iter()
        .map(|spec| MemoryFile {
            path: FilePath::from(spec.path.clone()),
            data: Bytes::from(spec.bytes()),
            permission: ExecutableMode::PosixNotExecutable,
        })
        .collect()
}

/// Constructs a `RyoQlQuery` from plain source text.
pub(crate) fn make_query(source: &str) -> Result<RyoQlQuery, ReplayError> {
    RyoQlQuery::try_from(QueryView::from(source))
        .map_err(|err| ReplayError::new(format!("invalid replay query: {err:?}")))
}

/// Constructs a `QueryRule` with `Always` applicability.
pub(crate) fn make_query_rule(source: &str) -> Result<QueryRule, ReplayError> {
    Ok(QueryRule {
        query: make_query(source)?,
        applicability: RuleApplicability::Always,
        path_filter: RulePathFilter::default(),
        parameters: BTreeMap::new(),
        observations: Vec::new(),
    })
}

/// Zero-cost inner measurement kit for kernel collaborators.
#[derive(Clone, Copy, Default)]
pub(crate) struct InnerOff;

impl Instruments for InnerOff {
    type Start = ();
    fn enter(&self, _point: PointName) -> Self::Start {}
    fn leave(&self, _start: Self::Start, _counts: &[MeasurementCount]) {}
    fn outcome(&self, _point: PointName, _outcome: OutcomeName) {}
}

/// Builds a standard walked-corpus `BatchQueryRequest` for `root` and `rules`.
pub(crate) fn walked_request(
    root: PathBuf,
    rules: BTreeMap<RuleId, QueryRule>,
) -> BatchQueryRequest {
    BatchQueryRequest {
        root,
        corpus: QueryCorpus::Disk(DiskListing::Walked),
        overlay: Vec::new(),
        rules,
        file_globs: Vec::new(),
        host_tables: Vec::new(),
        language: QueryLanguage::Recognized,
        project: QueryProjectScope {
            authority: QueryProjectAuthority {
                repository: ProjectRepository::FromCorpus,
                inventory: ProjectInventory::FromCorpus,
            },
            given_inventory: GivenProjectInventory::default(),
            search_scope: ProjectSearchScope::Undeclared,
        },
    }
}

/// Builds a disk-backed `BatchQueryRequest` from a fixture and directory.
pub(crate) fn build_request(
    fixture: &CorpusFixture,
    root: &Path,
    language: QueryLanguage,
) -> Result<BatchQueryRequest, ReplayError> {
    let mut rules = BTreeMap::new();
    for spec in &fixture.rules {
        let id = RuleId::try_from(WrittenText::from(spec.id.clone()))
            .map_err(|err| ReplayError::new(format!("{err:?}")))?;
        let mut rule = make_query_rule(&spec.query)?;
        rule.path_filter.include = fixture.globs.iter().cloned().map(QueryGlob).collect();
        rule.path_filter.exclude = fixture.excludes.iter().cloned().map(QueryGlob).collect();
        let _prev = rules.insert(id, rule);
    }
    let mut request = walked_request(root.to_path_buf(), rules);
    request.language = language;
    Ok(request)
}

/// Formats one `QueryReport` into deterministic oracle lines prefixed by `tag`.
pub(crate) fn format_report(
    op: &str,
    tag: &str,
    report: &QueryReport,
) -> Result<String, ReplayError> {
    if !report.unread.is_empty() || !report.unknowns.is_empty() || !report.skipped.is_empty() {
        return Err(ReplayError::new(format!(
            "unexpected partial {tag} report: {report:?}"
        )));
    }
    let mut rows = Vec::with_capacity(report.rows.len());
    for row in &report.rows {
        rows.push(format!(
            "{}:{:?}:{}",
            row.rule_id,
            row.subject,
            row.values.len()
        ));
    }
    rows.sort();
    Ok(format!(
        "{op}\t{tag}\trows={}\titems={}",
        rows.len(),
        rows.join(",")
    ))
}

/// Original file before any observed corpus walk.
#[derive(Eq, PartialEq)]
pub(crate) struct ExpectedCorpusFile {
    /// Path within this fixture.
    pub(crate) path: String,
    /// Untouched fixture bytes.
    pub(crate) bytes: Vec<u8>,
}

/// Independent corpus verification answer.
#[derive(Eq, PartialEq)]
pub(crate) struct ExpectedCorpus {
    /// Expected files sorted in path order.
    pub(crate) files: Vec<ExpectedCorpusFile>,
    /// Captured summary line.
    pub(crate) summary: Vec<String>,
}

impl<Owner: ?Sized> Counterexample<Owner> for ExpectedCorpus {
    fn change(&mut self) -> Result<(), ReplayError> {
        Counterexample::<Owner>::change(&mut self.summary)
    }
}

/// Prepared state for [`MemoryCorpusReplay`].
pub(crate) struct MemoryCorpusState {
    /// In-memory corpus files bound before timing.
    files: Vec<MemoryFile>,
    /// Component-selected kit observing `corpus.inventory`.
    kit: ComponentKit,
}

/// Replay case for the `corpus/memory` outbound adapter executed via `ryo_query::factory::new`.
pub(crate) struct MemoryCorpusReplay;

impl ReplayCase<RecordingKit> for MemoryCorpusReplay {
    const OPERATION: OperationId = OperationId::new("query.corpus.memory");
    type Prepared = MemoryCorpusState;
    type Expected = ExpectedCorpus;
    type Output<'a>
        = Result<Vec<ObservedFile>, ReplayError>
    where
        Self::Prepared: 'a;

    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let fixture = load_corpus(capture)?;
        let expected = expected_lines(capture, "query.corpus.memory\t")?;
        let mut files: Vec<ExpectedCorpusFile> = fixture
            .files
            .iter()
            .map(|file| ExpectedCorpusFile {
                path: file.path.clone(),
                bytes: file.bytes(),
            })
            .collect();
        files.sort_by(|left, right| left.path.cmp(&right.path));
        Ok(Preparation {
            prepared: MemoryCorpusState {
                files: memory_corpus_files(&fixture),
                kit: kit.at_point("corpus.inventory"),
            },
            expected: ExpectedCorpus {
                files,
                summary: expected,
            },
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let observed = Arc::new(Mutex::new(Vec::new()));
        let config = QueryConfig {
            cache: CacheSelection::Discard,
            corpus: CorpusSelection::Memory {
                files: std::mem::take(&mut state.files),
                inventory: GivenProjectInventory::default(),
            },
            scheduler: SchedulerSelection::Sequential,
            session_report: SessionReportSelection::Off,
            ..QueryConfig::default()
        };
        let (uc, _scans) = fixtures::build_replay_use_case(
            ReplayProgramsLoad::new(),
            config,
            Some(Arc::clone(&observed)),
            state.kit.clone(),
        );
        let id = RuleId::try_from(WrittenText::from("corpus_probe".to_owned()))
            .map_err(|err| ReplayError::new(format!("{err:?}")))?;
        let mut rules = BTreeMap::new();
        let _prev = rules.insert(id, make_query_rule("filesystem.line-count")?);
        let request = walked_request(PathBuf::from("memory"), rules);
        let _report = uc
            .query(request)
            .map_err(|err| ReplayError::new(err.to_string()))?;
        let mut captured = observed
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        captured.sort_by(|left, right| left.path.cmp(&right.path));
        Ok(captured)
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        verify_corpus_observations("query.corpus.memory", expected, actual, checks);
    }
}

/// Verifies every observed file path, byte payload, and project observation against `expected`.
pub(crate) fn verify_corpus_observations(
    operation: &str,
    expected: &ExpectedCorpus,
    actual: Result<Vec<ObservedFile>, ReplayError>,
    checks: &mut OracleChecks,
) {
    let files = match actual {
        Ok(files) => files,
        Err(error) => {
            checks.check("walked inventory", Err(error));
            return;
        }
    };
    let total_bytes: usize = files.iter().map(|file| file.bytes.len()).sum();
    let present = files
        .iter()
        .filter(|file| {
            file.entry_state == ObservedEntryState::File
                && file.batch_matched
                && file.scope_undeclared
        })
        .count();
    let summary = format!(
        "{operation}\tfiles={}\tbytes={total_bytes}\tpresent={present}",
        files.len()
    );
    matches_rows(checks, "walked inventory", &expected.summary, &[summary]);
    for (index, reference) in expected.files.iter().enumerate() {
        let matched = files.get(index).is_some_and(|observed| {
            observed.path == reference.path
                && observed.bytes == reference.bytes
                && observed.entry_state == ObservedEntryState::File
                && observed.batch_matched
                && observed.scope_undeclared
        });
        checks.check(
            &format!("file {index}"),
            if matched {
                Ok(())
            } else {
                Err(ReplayError::new(format!(
                    "wrong corpus file or bytes at {}",
                    reference.path
                )))
            },
        );
    }
}
