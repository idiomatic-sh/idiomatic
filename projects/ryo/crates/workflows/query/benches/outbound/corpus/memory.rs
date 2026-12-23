//! Replay the `corpus/memory` outbound adapter across all four corpora and provide shared corpus
//! fixture helpers.
use crate::fixtures;
use crate::fixtures::{ObservedFile, ReplayProgramsLoad};
use crate::language::{EmptyLinkedProject, EmptyWalkReader};
use core::marker::PhantomData;
use instrumentation::{Instruments, MeasurementCount, Off, OutcomeName, PointName};
use ryo_language::TokenDemand;
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::author::types::{
    Bytes, FilePath, GivenProjectInventory, ObservedEntryState, ProjectSearchScope,
};
use ryo_language::author::types::{FixedNames, ProjectEntries, SourcePath};
use ryo_language::connection as language_connection;
use ryo_language::connection::concepts::language_port::errors::LanguageError;
use ryo_language::connection::concepts::language_port::interface::LanguagePortServicePort;
use ryo_language::connection::concepts::language_port::types::{
    ManifestReading, ProjectAnswer, ProjectToRead,
};
use ryo_language::connection::concepts::project_rows::types::ProjectFileRows;
use ryo_language::connection::concepts::source_words::types::SourceWords;
use ryo_language::connection::concepts::vocabulary::types::{
    FieldNames, LinkedName, LinkedNames, ParseConfigurationIdentity, SkippedDirectory,
    UnknownReasons, WalkKinds, WalkVocabulary, WordForm,
};
use ryo_language::connection::concepts::walk_engine::interface::WalkEngineServicePort;
use ryo_language::connection::concepts::walk_engine::types::OptionalCapabilities;
use ryo_language::connection::interface::ConnectionServicePort as _;
use ryo_language::connection::types::{
    Coverage, FileRelation, FillDemand, LanguageBuild, LanguageConnection, ProjectUse, Recognition,
    RenderSupport,
};
use ryo_operators::run::types::TextCarriage;
use ryo_plan::lower::errors::WrittenText;
use ryo_plan::lower::schema::RuleId;
use ryo_query::inbound::use_cases::query::interface::QueryUseCase as _;
use ryo_query::inbound::use_cases::query::types::{
    BatchQueryRequest, CacheSelection, CorpusSelection, DiskListing, ExecutableMode, MemoryFile,
    ProjectInventory, ProjectRepository, QueryConfig, QueryCorpus, QueryGlob, QueryLanguage,
    QueryProjectAuthority, QueryProjectScope, QueryReport, QueryRule, RuleApplicability,
    RulePathFilter, SchedulerSelection, SessionReportSelection,
};
use ryo_relations::catalog::types::{Expansions, Relation};
use ryo_relations::description::types::{KindVocabularies, KindVocabulary, KindWord, LanguageName};
use ryo_relations::terms::types::{AbsenceCause, UnknownName};
use ryo_replay::{
    Capture, ComponentKit, Counterexample, OperationId, OracleChecks, Preparation, RecordingKit,
    ReplayCase, ReplayError,
};
use ryo_ryoql::query_tokens::types::QueryView;
use ryo_ryoql::ryo_ql_syntax::schema::RyoQlQuery;
use ryo_table::table::types::{Count, NameText};
use ryo_tree::tree_read::types::KindBits;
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

/// Evidence collected from one corpus replay run (walked listing + missing-path probe).
pub(crate) struct CorpusRunEvidence {
    /// Whether the walked root succeeded without unread failures.
    pub(crate) root_usable: bool,
    /// Observed files sorted in path order.
    pub(crate) files: Vec<ObservedFile>,
    /// Whether querying an absent path returned a non-empty unread diagnostic.
    pub(crate) missing_nonempty: bool,
}

/// Replay case for the `corpus/memory` outbound adapter executed via `ryo_query::factory::new`.
pub(crate) struct MemoryCorpusReplay;

impl ReplayCase<RecordingKit> for MemoryCorpusReplay {
    const OPERATION: OperationId = OperationId::new("query.corpus.memory");
    type Prepared = MemoryCorpusState;
    type Expected = ExpectedCorpus;
    type Output<'a>
        = Result<CorpusRunEvidence, ReplayError>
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
            config.clone(),
            Some(Arc::clone(&observed)),
            state.kit.clone(),
        );
        let id = RuleId::try_from(WrittenText::from("corpus_probe".to_owned()))
            .map_err(|err| ReplayError::new(format!("{err:?}")))?;
        let mut rules = BTreeMap::new();
        let _prev = rules.insert(id, make_query_rule("filesystem.line-count")?);
        let request = walked_request(PathBuf::from("memory"), rules.clone());
        let walked_report = uc
            .query(request)
            .map_err(|err| ReplayError::new(err.to_string()))?;
        let root_usable = walked_report.unread.is_empty();
        let (missing_uc, _missing_scans) =
            fixtures::build_replay_use_case(ReplayProgramsLoad::new(), config, None, Off);
        let mut missing_request = walked_request(PathBuf::from("memory"), rules);
        missing_request.corpus = QueryCorpus::Disk(DiskListing::Listed(vec![FilePath::from(
            "missing.absent".to_owned(),
        )]));
        let missing_report = missing_uc
            .query(missing_request)
            .map_err(|err| ReplayError::new(err.to_string()))?;
        let missing_nonempty = missing_report
            .unread
            .iter()
            .any(|unread| unread.path.as_ref() == "missing.absent" && !unread.reason.0.is_empty());
        let mut captured = observed
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        captured.sort_by(|left, right| left.path.cmp(&right.path));
        Ok(CorpusRunEvidence {
            root_usable,
            files: captured,
            missing_nonempty,
        })
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        verify_corpus_observations("query.corpus.memory", false, expected, actual, checks);
    }
}

/// Verifies every observed file path, byte payload, executable flag, missing-path diagnostic, and
/// project observation against `expected`.
pub(crate) fn verify_corpus_observations(
    operation: &str,
    include_expected_files: bool,
    expected: &ExpectedCorpus,
    actual: Result<CorpusRunEvidence, ReplayError>,
    checks: &mut OracleChecks,
) {
    let evidence = match actual {
        Ok(evidence) => evidence,
        Err(error) => {
            checks.check("walked inventory", Err(error));
            return;
        }
    };
    let files = &evidence.files;
    let total_bytes: usize = files.iter().map(|file| file.bytes.len()).sum();
    let stats = files.len();
    let exec = files.iter().filter(|file| file.executable).count();
    let present = files
        .iter()
        .filter(|file| {
            file.entry_state == ObservedEntryState::File
                && file.batch_matched
                && file.scope_undeclared
        })
        .count();
    let observed = files
        .iter()
        .filter(|file| file.entry_state == ObservedEntryState::File)
        .count();
    let summary = if include_expected_files {
        format!(
            "{operation}\troot_ok={}\tfiles={}\tbytes={total_bytes}\tstats={stats}\texec={exec}\tpresent={present}\tobserved={observed}\tmissing_nonempty={}\texpected_files={}",
            evidence.root_usable,
            files.len(),
            evidence.missing_nonempty,
            expected.files.len()
        )
    } else {
        format!(
            "{operation}\troot_usable={}\tfiles={}\tbytes={total_bytes}\tstats={stats}\texec={exec}\tpresent={present}\tobserved={observed}\tmissing_nonempty={}",
            evidence.root_usable,
            files.len(),
            evidence.missing_nonempty
        )
    };
    matches_rows(checks, "walked inventory", &expected.summary, &[summary]);
    for (index, reference) in expected.files.iter().enumerate() {
        let matched = files.get(index).is_some_and(|seen| {
            seen.path == reference.path
                && seen.bytes == reference.bytes
                && !seen.executable
                && seen.entry_state == ObservedEntryState::File
                && seen.batch_matched
                && seen.scope_undeclared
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

/// Minimal walk engine supplying `SyntaxTree` with kinds `["entry", "comment"]` for the
/// persisted `.ryopack` fixture (`tests/fixtures/load/persisted`).
#[derive(Debug, Default)]
pub(crate) struct SampleWalk;

impl WalkEngineServicePort for SampleWalk {
    type Reader<'a>
        = EmptyWalkReader
    where
        Self: 'a;

    fn capabilities(&self) -> OptionalCapabilities {
        OptionalCapabilities::default()
    }
    fn configuration_identity(&self) -> ParseConfigurationIdentity<'_> {
        ParseConfigurationIdentity::from("sample")
    }
    fn coverage(&self, relation: Relation) -> Coverage {
        if relation == Relation::SyntaxTree {
            Coverage::Answers
        } else {
            Coverage::Absent(AbsenceCause::NoSuchConstruct)
        }
    }
    fn includes_expansions(&self, _relation: Relation) -> Expansions {
        Expansions::Excluded
    }
    fn kind_count(&self) -> Count {
        Count::from(2_usize)
    }
    fn named_declarations(&self) -> &'static [FileRelation] {
        &[]
    }
    fn open(&self) -> Self::Reader<'_> {
        EmptyWalkReader
    }
    fn fill_demand(&self, _: Relation) -> FillDemand {
        FillDemand::Unwanted
    }
    fn node_id_demand(&self) -> TokenDemand {
        TokenDemand::NodesOnly
    }
    fn projections(&self) -> &'static [Relation] {
        &[Relation::SyntaxTree]
    }
    fn recognizes(&self, path: SourcePath<'_>) -> Recognition {
        if path.as_ref().ends_with(".sample") {
            Recognition::Reads
        } else {
            Recognition::Declines
        }
    }
    fn render_support(&self) -> RenderSupport {
        RenderSupport::Unsupported
    }
    fn skips(&self) -> &'static [SkippedDirectory] {
        &[]
    }
    fn source_words(&self) -> SourceWords {
        SourceWords::Undeclared
    }

    fn classify_source_words(&self, texts: &[NameText<'_>], out: &mut [WordForm]) {
        for (_, slot) in texts.iter().zip(out) {
            *slot = WordForm::NotIdentifier;
        }
    }
    fn spells(&self, _kind: KindBits) -> TextCarriage {
        TextCarriage::Omitted
    }
    fn unknown_reasons(&self) -> &'static [UnknownName] {
        &[]
    }
    fn uses_project(&self) -> ProjectUse {
        ProjectUse::Ignores
    }
    fn vocabulary(&self) -> WalkVocabulary {
        WalkVocabulary {
            grammar: Vec::new(),
            roots: Vec::new(),
            node_kinds: 0_usize.into(),
            kinds: WalkKinds(vec![NameText::from("entry"), NameText::from("comment")]),
            fields: FieldNames(Vec::new()),
            fixed: FixedNames(Vec::new()),
        }
    }
}

/// Language port matching the persisted `.ryopack` fixture's `"sample"` language vocabulary.
pub(crate) struct SampleLanguage<I> {
    /// Single `"sample"` language connection.
    connections: Vec<LanguageConnection<SampleWalk, EmptyLinkedProject>>,
    /// Measurement kit type witness.
    instruments: PhantomData<I>,
}

impl<I: Instruments> SampleLanguage<I> {
    /// Builds the `"sample"` language port supplying `SyntaxTree` with kinds `entry` and `comment`.
    pub(crate) fn new() -> Self {
        let connection = language_connection::factory::new(SampleWalk, EmptyLinkedProject, Off)
            .connect(
                LanguageName::from("sample".to_owned()),
                LanguageBuild::from("sample-v1".to_owned()),
            );
        Self {
            connections: vec![connection],
            instruments: PhantomData,
        }
    }
}

impl<I: Instruments> LanguagePortServicePort for SampleLanguage<I> {
    type Walk = SampleWalk;
    type Project = EmptyLinkedProject;
    type Instruments = I;

    fn connections(&self) -> &[LanguageConnection<Self::Walk, Self::Project>] {
        &self.connections
    }

    fn kind_vocabularies(&self) -> KindVocabularies {
        KindVocabularies(vec![KindVocabulary {
            grammar: Vec::new(),
            roots: Vec::new(),
            language: LanguageName::from("sample".to_owned()),
            kinds: vec![
                KindWord::from("entry".to_owned()),
                KindWord::from("comment".to_owned()),
            ],
            fields: Vec::new(),
            fixed: Vec::new(),
        }])
    }

    fn linked(&self) -> LinkedNames {
        LinkedNames(vec![LinkedName::from("sample".to_owned())])
    }

    fn project(
        &self,
        _project: &ProjectToRead<'_>,
        _symbols: &mut Symbols,
        _rows: &mut ProjectFileRows,
    ) -> Result<ProjectAnswer, LanguageError> {
        Ok(ProjectAnswer::default())
    }

    fn project_entries(&self, _project: &ProjectToRead<'_>) -> ProjectEntries {
        ProjectEntries::default()
    }

    fn reads_manifest(&self, _path: &FilePath) -> ManifestReading {
        ManifestReading::NotRead
    }

    fn unknown_reasons(&self) -> UnknownReasons {
        UnknownReasons::default()
    }
}
