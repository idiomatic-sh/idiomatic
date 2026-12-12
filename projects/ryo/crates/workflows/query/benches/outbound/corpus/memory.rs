//! Replay the `corpus/memory` outbound adapter across all four corpora and provide shared corpus fixture helpers.

use instrumentation::{Instruments, MeasurementCount, OutcomeName, PointName};
use ryo_language::{FilePath, GivenProjectInventory, ProjectSearchScope, RootPath};
use ryo_plan::{RuleId, WrittenText};
use ryo_query::application::pipeline::types::{
    Corpus, CorpusQueryRequest, NamedQuery, QueryReport,
};
use ryo_query::domain::admit::types::{QueryApplicability, SourceLanguage};
use ryo_query::outbound::corpus::factory::memory as memory_corpus;
use ryo_query::outbound::corpus::interface::CorpusPort as _;
use ryo_query::outbound::corpus::types::{
    ClosedInventory, CorpusEntry, CorpusFile, CorpusInput, CorpusInventory, CorpusListing,
    FileExecutable, FileStat, OriginatingRoot, OwnedCorpusEntry, OwnedFileBytes,
    ProjectAuthorityInputs, RepositorySource, RootState,
};
use ryo_query::{Glob, GlobSchema};
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use ryo_ryoql::{QueryView, RyoQlQuery};
use std::collections::BTreeMap;
use std::marker::PhantomData;
use std::path::{Path, PathBuf};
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
    pub id: String,
    /// Rule text string (`cross_file` for cross-file, `???` for broken).
    pub query: String,
}

/// Decoded corpus specification from `corpus.txt`.
#[derive(Clone, Debug)]
pub(crate) struct CorpusFixture {
    /// Replay scenario mode (`warm_cache`, `edit_invalidation`, `refusal`, `cross_file_globs`).
    pub mode: String,
    /// Include glob patterns.
    pub globs: Vec<String>,
    /// Exclude glob patterns.
    pub excludes: Vec<String>,
    /// Rule specifications.
    pub rules: Vec<CorpusRuleSpec>,
    /// Corpus files.
    pub files: Vec<CorpusFileSpec>,
    /// Optional edit `(path, new_line_count)` for edit invalidation.
    pub edit: Option<(String, usize)>,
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

/// Builds `CorpusFile` entries for in-memory adapters.
pub(crate) fn memory_corpus_files(fixture: &CorpusFixture) -> Vec<CorpusFile> {
    fixture
        .files
        .iter()
        .map(|spec| CorpusFile {
            path: FilePath::from(spec.path.clone()),
            bytes: OwnedFileBytes::from(spec.bytes()),
            executable: FileExecutable::PosixNotExecutable,
        })
        .collect()
}

/// Constructs a `RyoQlQuery` from plain source text.
pub(crate) fn make_query(source: &str) -> RyoQlQuery {
    RyoQlQuery::try_from(QueryView::from(source)).expect("replay query text is non-empty")
}

/// Constructs a `NamedQuery` with `Always` applicability.
pub(crate) fn make_named_query(source: &str) -> NamedQuery {
    NamedQuery {
        query: make_query(source),
        applicability: QueryApplicability::Always,
        include: Vec::new(),
        exclude: Vec::new(),
        parameters: BTreeMap::new(),
        observations: Vec::new(),
    }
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

/// Builds a disk-backed `CorpusQueryRequest` from a fixture and directory.
pub(crate) fn build_request(
    fixture: &CorpusFixture,
    root: &Path,
    language: SourceLanguage,
) -> Result<CorpusQueryRequest, ReplayError> {
    let mut rules = BTreeMap::new();
    for spec in &fixture.rules {
        let id = RuleId::try_from(WrittenText::from(spec.id.clone()))
            .map_err(|err| ReplayError::new(format!("{err:?}")))?;
        let mut named = make_named_query(&spec.query);
        for glob in &fixture.globs {
            named.include.push(
                Glob::try_from(GlobSchema::from(glob.clone()))
                    .map_err(|err| ReplayError::new(format!("{err:?}")))?,
            );
        }
        for excl in &fixture.excludes {
            named.exclude.push(
                Glob::try_from(GlobSchema::from(excl.clone()))
                    .map_err(|err| ReplayError::new(format!("{err:?}")))?,
            );
        }
        let _prev = rules.insert(id, named);
    }
    Ok(CorpusQueryRequest {
        project_inputs: ProjectAuthorityInputs {
            repository: RepositorySource::FromCorpus,
            inventory: ClosedInventory::FromCorpus,
        },
        given_project_inventory: GivenProjectInventory::default(),
        source_language: language,
        root: root.to_path_buf(),
        project_search_scope: ProjectSearchScope::Undeclared,
        rules,
        files: Vec::new(),
        hosted: Vec::new(),
        corpus: Corpus::Disk(CorpusListing::Walked),
        beside: Vec::new(),
    })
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
    // These captures emit one column named lines as both the subject and the key.
    // The replay scan and the closed worker both supply location (1, 1).
    let mut rows = Vec::with_capacity(report.rows.len());
    for row in &report.rows {
        let valid = matches!(row.columns.as_slice(), [col] if col.name.as_ref() == "lines" && col.value == row.subject)
            && row.key.0.as_slice() == std::slice::from_ref(&row.subject)
            && matches!(row.place, ryo_tree::Place::At { line, column } if u32::from(line) == 1 && u32::from(column) == 1);
        if !valid {
            return Err(ReplayError::new(format!("unexpected {tag} row: {row:?}")));
        }
        rows.push(format!(
            "{}:{:?}:{}",
            row.rule,
            row.subject,
            row.columns.len()
        ));
    }
    rows.sort();
    Ok(format!(
        "{op}\t{tag}\trows={}\titems={}",
        rows.len(),
        rows.join(",")
    ))
}

/// Prepared state for [`MemoryCorpusReplay`].
pub(crate) struct MemoryCorpusState<I> {
    /// Decoded corpus fixture.
    fixture: CorpusFixture,
    /// Recording measurement kit.
    kit: I,
}

/// Replay case for `corpus::factory::memory` covering all 8 `CorpusPort` methods.
pub(crate) struct MemoryCorpusReplay<I>(PhantomData<I>);

impl<I> ReplayCase<I> for MemoryCorpusReplay<I>
where
    I: Instruments + 'static,
{
    const OPERATION: OperationId = OperationId::new("query.corpus.memory");
    type Prepared = MemoryCorpusState<I>;
    type Expected = Vec<String>;
    type Output<'a>
        = Result<Vec<String>, ReplayError>
    where
        Self::Prepared: 'a;

    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let fixture = load_corpus(capture)?;
        let expected = expected_lines(capture, "query.corpus.memory\t")?;
        Ok(Preparation {
            prepared: MemoryCorpusState { fixture, kit },
            expected,
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let files = memory_corpus_files(&state.fixture);
        let adapter = memory_corpus(files, GivenProjectInventory::default(), state.kit.clone());
        let root_usable = matches!(adapter.root(), RootState::Usable);
        let inv = adapter
            .inventory(CorpusListing::Walked)
            .map_err(|err| ReplayError::new(err.to_string()))?;
        let paths: Vec<FilePath> = match inv {
            CorpusInventory::Walked(entries) => entries
                .into_iter()
                .filter_map(|item| match item {
                    CorpusInput::Available(OwnedCorpusEntry::Stamped(entry)) => Some(entry.path),
                    CorpusInput::Available(OwnedCorpusEntry::Listed(path)) => Some(path),
                    CorpusInput::ReadFailed { .. } | CorpusInput::Unreadable { .. } => None,
                })
                .collect(),
            CorpusInventory::Listed { paths, .. } => paths.as_ref().to_vec(),
        };
        let mut total_bytes = 0_usize;
        let mut found_stats = 0_usize;
        let mut exec_true = 0_usize;
        let mut present_obs = 0_usize;
        for path in &paths {
            let version = adapter
                .read(CorpusEntry::Listed(path))
                .map_err(|err| ReplayError::new(err.to_string()))?;
            total_bytes += version.bytes.as_ref().len();
            let st = adapter
                .stat(path)
                .map_err(|err| ReplayError::new(err.to_string()))?;
            if matches!(st, FileStat::Found(_)) {
                found_stats += 1;
            }
            let exec = adapter
                .executable(path)
                .map_err(|err| ReplayError::new(err.to_string()))?;
            if matches!(exec, FileExecutable::PosixExecutable) {
                exec_true += 1;
            }
            if !matches!(
                adapter.observe_entry(Path::new(path.as_ref())),
                ryo_language::ObservedEntryState::Missing
            ) {
                present_obs += 1;
            }
        }
        let missing = adapter.missing_contribution(
            &OriginatingRoot::from(RootPath::from("memory".to_owned())),
            &FilePath::from("missing.absent".to_owned()),
        );
        let mut observed_count = 0_usize;
        adapter.observed(|_p, _s| observed_count += 1);
        Ok(vec![format!(
            "query.corpus.memory\troot_usable={root_usable}\tfiles={}\tbytes={total_bytes}\tstats={found_stats}\texec={exec_true}\tpresent={present_obs}\tobserved={observed_count}\tmissing_nonempty={}",
            paths.len(),
            !missing.0.is_empty()
        )])
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        match actual {
            Ok(rows) => matches_rows(checks, "query.corpus.memory summary", expected, &rows),
            Err(err) => checks.check("query.corpus.memory summary", Err(err)),
        }
    }
}
