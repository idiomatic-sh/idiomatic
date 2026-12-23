//! Replay the `validate` inbound use case across all four corpora and measure paired N/4N growth.
use instrumentation::{Instruments, Off};
use ryo_language::KindBits;
use ryo_language::TokenDemand;
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::author::types::{
    Bytes, FilePath, ManifestName, ObservedEntries, PrimaryFileRole, ProjectEntries, SourcePath,
};
use ryo_language::connection as language_connection;
use ryo_language::connection::concepts::language_port::errors::LanguageError;
use ryo_language::connection::concepts::language_port::interface::LanguagePortServicePort;
use ryo_language::connection::concepts::language_port::types::{
    ManifestReading, ProjectAnswer, ProjectToRead,
};
use ryo_language::connection::concepts::manifest::types::{
    PerFileSupport, ProjectRequest, Resolved,
};
use ryo_language::connection::concepts::project_rows::types::ProjectFileRows;
use ryo_language::connection::concepts::source_words::types::SourceWords;
use ryo_language::connection::concepts::typed_reader::interface::{
    NumberedConsumerServicePort, VisitServicePort,
};
use ryo_language::connection::concepts::vocabulary::types::{
    LinkedNames, ParseConfigurationIdentity, SkippedDirectory, UnknownReasons, WalkVocabulary,
    WordForm,
};
use ryo_language::connection::concepts::walk_engine::interface::{
    NumberedReaderServicePort, WalkEngineServicePort,
};
use ryo_language::connection::concepts::walk_engine::types::OptionalCapabilities;
use ryo_language::connection::errors::{ProjectError, WalkError};
use ryo_language::connection::interface::ConnectionServicePort as _;
use ryo_language::connection::types::FillDemand;
use ryo_language::connection::types::{
    Coverage, FileColumn, FileRelation, LanguageBuild, LanguageConnection, ProjectUse, Recognition,
    RenderSupport, VisitRequest,
};
use ryo_language::project::concepts::linked::interface::LinkedServicePort;
use ryo_operators::run::types::TextCarriage;
use ryo_plan::lower::interface::LowerServicePort;
use ryo_relations::catalog::types::{Expansions, NameRef, Relation};
use ryo_relations::cells::types::FileId;
use ryo_relations::description::types::{
    KindVocabularies, KindVocabulary, KindWord, LanguageName, RelationName,
};
use ryo_relations::terms::types::{AbsenceCause, UnknownName};
use ryo_replay::{
    Capture, ComponentKit, Counterexample, OperationId, OracleChecks, Preparation, RecordingKit,
    ReplayCase, ReplayError,
};
use ryo_ryoql::check::interface::CheckServicePort;
use ryo_ryoql::check::types::{NamedRelationSchema, QueryRequest};
use ryo_ryoql::query_tokens::types::QueryView;
use ryo_ryoql::ryo_ql_syntax::schema::{
    QueryBundle, QueryModuleCatalog, QueryModuleSource, RyoQlQuery,
};
use ryo_ryoql::ryo_ql_syntax::types::QueryModuleText;
use ryo_table::table::types::{CellKind, Count, NameText, ShapeColumn};
use ryo_validate::inbound::use_cases::validate::errors::ValidateError;
use ryo_validate::inbound::use_cases::validate::interface::ValidateUseCase as _;
use ryo_validate::inbound::use_cases::validate::types::{ValidateReport, ValidateRequest};
use std::marker::PhantomData;
use std::sync::{Mutex, OnceLock, PoisonError};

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

/// Build an uninstrumented production checker.
pub(crate) fn check_service() -> impl CheckServicePort {
    crate::runtime_factory::check_service(Off)
}

/// Build an uninstrumented production lowerer.
pub(crate) fn lower_service() -> impl LowerServicePort {
    crate::runtime_factory::lower_service(Off)
}

/// Minimal `NumberedReaderServicePort` stub for corpus language connections.
pub(crate) struct CorpusReader;

/// Visit session stub produced from [`CorpusReader`].
pub(crate) struct CorpusSession;

impl NumberedReaderServicePort for CorpusReader {
    type Session<'a, C>
        = CorpusSession
    where
        C: NumberedConsumerServicePort + 'a;
    fn release_tree(&mut self) {}
}

impl<C: NumberedConsumerServicePort> From<(&mut CorpusReader, &mut C)> for CorpusSession {
    fn from(_: (&mut CorpusReader, &mut C)) -> Self {
        Self
    }
}

impl VisitServicePort for CorpusSession {
    fn visit(&mut self, _visit: VisitRequest<'_>, _symbols: &mut Symbols) -> Result<(), WalkError> {
        Err(WalkError::Unsupported)
    }
}

/// Walk engine stub publishing corpus-declared named relations via `named_declarations()`.
pub(crate) struct CorpusWalk {
    /// Declared named relations loaded from `named-schema.capture`.
    declarations: &'static [FileRelation],
}

impl WalkEngineServicePort for CorpusWalk {
    type Reader<'a> = CorpusReader;
    fn capabilities(&self) -> OptionalCapabilities {
        OptionalCapabilities::default()
    }

    fn configuration_identity(&self) -> ParseConfigurationIdentity<'_> {
        ParseConfigurationIdentity::from("corpus-walk")
    }

    fn coverage(&self, _relation: Relation) -> Coverage {
        Coverage::Absent(AbsenceCause::NoSuchConstruct)
    }

    fn includes_expansions(&self, _relation: Relation) -> Expansions {
        Expansions::Excluded
    }

    fn kind_count(&self) -> Count {
        Count::from(0_usize)
    }

    fn named_declarations(&self) -> &'static [FileRelation] {
        self.declarations
    }

    fn open(&self) -> Self::Reader<'_> {
        CorpusReader
    }

    fn fill_demand(&self, _: Relation) -> FillDemand {
        FillDemand::Unwanted
    }
    fn node_id_demand(&self) -> TokenDemand {
        TokenDemand::NodesOnly
    }
    fn projections(&self) -> &'static [Relation] {
        &[]
    }

    fn recognizes(&self, _path: SourcePath<'_>) -> Recognition {
        Recognition::Declines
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
        WalkVocabulary::default()
    }
}

/// Minimal `LinkedServicePort` stub for corpus language connections.
pub(crate) struct CorpusProject;

impl LinkedServicePort for CorpusProject {
    fn coverage(&self, _relation: Relation) -> Coverage {
        Coverage::Absent(AbsenceCause::NoManifests)
    }

    fn per_file_support(&self) -> PerFileSupport {
        PerFileSupport::Unsupported
    }

    fn per_file_relations(&self) -> &'static [Relation] {
        &[]
    }

    fn file_entries(
        &self,
        _request: &ProjectRequest<'_>,
        _file: FileId,
        _bytes: &Bytes,
        _entries: &mut ProjectEntries,
    ) {
    }

    fn file_rows(
        &self,
        _request: &ProjectRequest<'_>,
        _file: FileId,
        _bytes: &Bytes,
        _observed: &ObservedEntries,
        _symbols: &mut Symbols,
        _rows: &mut ProjectFileRows,
    ) -> Result<Resolved, ProjectError> {
        Err(ProjectError::Unsupported)
    }

    fn manifest_names(&self) -> &'static [ManifestName] {
        &[]
    }

    fn primary_role(&self, _path: SourcePath<'_>) -> PrimaryFileRole {
        PrimaryFileRole::Source
    }

    fn project(
        &self,
        _request: &ProjectRequest<'_>,
        _symbols: &mut Symbols,
        _out: &mut ProjectFileRows,
    ) -> Result<Resolved, ProjectError> {
        Ok(Resolved::default())
    }

    fn project_entries(&self, _request: &ProjectRequest<'_>, _entries: &mut ProjectEntries) {}
}

/// Cached mapping from schema lists to interned static [`FileRelation`] slices.
type InternedSchemas = Vec<(Vec<NamedRelationSchema>, &'static [FileRelation])>;

/// Global bounded cache of interned corpus schema declarations.
static INTERNED_SCHEMAS: OnceLock<Mutex<InternedSchemas>> = OnceLock::new();

/// Interns one corpus's declared named schemas once per distinct schema list for `WalkEngine`.
fn intern_file_relations(schemas: &[NamedRelationSchema]) -> &'static [FileRelation] {
    if schemas.is_empty() {
        return &[];
    }
    let cache = INTERNED_SCHEMAS.get_or_init(|| Mutex::new(Vec::new()));
    let mut guard = cache.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some((_, existing)) = guard.iter().find(|(key, _)| key.as_slice() == schemas) {
        return existing;
    }
    let relations: Vec<FileRelation> = schemas
        .iter()
        .map(|schema| {
            let rel_name: &'static str =
                Box::leak(schema.name.as_ref().to_owned().into_boxed_str());
            let columns: Vec<FileColumn> = schema
                .columns
                .iter()
                .map(|column| {
                    let col_name: &'static str =
                        Box::leak(column.name.as_ref().to_owned().into_boxed_str());
                    FileColumn {
                        name: NameRef::from(col_name),
                        kind: column.kind,
                    }
                })
                .collect();
            let leaked_cols: &'static [FileColumn] = Box::leak(columns.into_boxed_slice());
            FileRelation {
                name: NameRef::from(rel_name),
                columns: leaked_cols,
            }
        })
        .collect();
    let leaked_rels: &'static [FileRelation] = Box::leak(relations.into_boxed_slice());
    guard.push((schemas.to_vec(), leaked_rels));
    leaked_rels
}

/// Language port carrying one corpus's syntax kind vocabulary and declared named relations.
pub(crate) struct CorpusLanguage<I> {
    /// Recorder type bound by this replay.
    worker: PhantomData<I>,
    /// Linked syntax kind vocabulary for the corpus.
    kinds: KindVocabularies,
    /// Linked language connections exposing corpus-declared named relations.
    connections: Vec<LanguageConnection<CorpusWalk, CorpusProject>>,
}

impl<I: Instruments> CorpusLanguage<I> {
    /// Wrap `kinds` and optional declared named schemas as a [`LanguagePortServicePort`].
    pub(crate) fn new(kinds: KindVocabularies, declared: &[NamedRelationSchema]) -> Self {
        let connections = if declared.is_empty() {
            Vec::new()
        } else {
            vec![
                language_connection::factory::new(
                    CorpusWalk {
                        declarations: intern_file_relations(declared),
                    },
                    CorpusProject,
                    Off,
                )
                .connect(
                    LanguageName::from(String::from("corpus")),
                    LanguageBuild::from(String::from("replay")),
                ),
            ]
        };
        Self {
            kinds,
            connections,
            worker: PhantomData,
        }
    }
}

impl<I: Instruments> LanguagePortServicePort for CorpusLanguage<I> {
    type Walk = CorpusWalk;
    type Project = CorpusProject;
    type Instruments = I;
    fn kind_vocabularies(&self) -> KindVocabularies {
        self.kinds.clone()
    }

    fn connections(&self) -> &[LanguageConnection<CorpusWalk, CorpusProject>] {
        &self.connections
    }

    fn linked(&self) -> LinkedNames {
        LinkedNames(Vec::new())
    }

    fn project(
        &self,
        _read: &ProjectToRead<'_>,
        _symbols: &mut Symbols,
        _writer: &mut ProjectFileRows,
    ) -> Result<ProjectAnswer, LanguageError> {
        Ok(ProjectAnswer {
            refused: Vec::new(),
            unlisted: Vec::new(),
            consulted: Vec::new(),
            observed_entries: Vec::new(),
        })
    }

    fn project_entries(&self, _read: &ProjectToRead<'_>) -> ProjectEntries {
        ProjectEntries(Vec::new())
    }

    fn reads_manifest(&self, _path: &FilePath) -> ManifestReading {
        ManifestReading::NotRead
    }

    fn unknown_reasons(&self) -> UnknownReasons {
        UnknownReasons(Vec::new())
    }
}

/// Restored multi-corpus workload for `validate`, `check`, and `judge` replays.
pub(crate) struct CorpusInputs {
    /// Rule identifiers in `roots.list` order.
    pub rule_ids: Vec<String>,
    /// Front-check requests matching `rule_ids` (with declared named schemas attached).
    pub check_requests: Vec<QueryRequest>,
    /// Language-declared named relation schemas loaded dynamically from `named-schema.capture`.
    pub declared: Vec<NamedRelationSchema>,
    /// Syntax kind vocabulary for the corpus.
    pub kinds: KindVocabularies,
}

/// Load a module catalog from a tab-separated inventory file, or `-` for empty.
fn catalog_from(capture: &Capture, list_path: &str) -> Result<QueryModuleCatalog, ReplayError> {
    if list_path == "-" {
        return QueryModuleCatalog::try_from(Vec::new())
            .map_err(|error| ReplayError::new(error.to_string()));
    }
    let inventory = text(capture, list_path)?;
    let fragments = inventory
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|row| {
            let (id, path) = row
                .split_once('\t')
                .ok_or_else(|| ReplayError::new("missing fragment identity or path"))?;
            let body = text(capture, path)?;
            QueryModuleSource::try_from(QueryModuleText {
                id: QueryView::from(id),
                text: QueryView::from(body),
            })
            .map_err(|error| ReplayError::new(error.to_string()))
        })
        .collect::<Result<Vec<_>, _>>()?;
    QueryModuleCatalog::try_from(fragments).map_err(|error| ReplayError::new(error.to_string()))
}

/// Load optional declared named relation schemas dynamically from `named-schema.capture`.
fn load_named(capture: &Capture) -> Result<Vec<NamedRelationSchema>, ReplayError> {
    let Ok(raw) = text(capture, "named-schema.capture") else {
        return Ok(Vec::new());
    };
    if raw.trim().is_empty() {
        return Ok(Vec::new());
    }
    let mut schemas: Vec<NamedRelationSchema> = Vec::new();
    for line in raw.lines().filter(|row| !row.trim().is_empty()) {
        let mut parts = line.split('\t');
        let relation = parts
            .next()
            .ok_or_else(|| ReplayError::new("missing relation name in named-schema"))?;
        let name = parts
            .next()
            .ok_or_else(|| ReplayError::new("missing column name in named-schema"))?;
        let kind_text = parts
            .next()
            .ok_or_else(|| ReplayError::new("missing column kind in named-schema"))?;
        let kind = match kind_text {
            "Node" => CellKind::Node,
            "Symbol" => CellKind::Symbol,
            "Number" => CellKind::Number,
            "File" => CellKind::File,
            "Span" => CellKind::Span,
            other => {
                return Err(ReplayError::new(format!(
                    "unexpected declared column kind {other}"
                )));
            }
        };
        let column = ShapeColumn {
            name: name.to_owned().into(),
            kind,
        };
        if let Some(existing) = schemas
            .iter_mut()
            .find(|schema| schema.name.as_ref() == relation)
        {
            existing.columns.push(column);
        } else {
            schemas.push(NamedRelationSchema {
                name: RelationName::from(relation.to_owned()),
                columns: vec![column],
            });
        }
    }
    Ok(schemas)
}

/// Load the corpus syntax kind vocabulary from `kinds.list`.
fn load_kinds(capture: &Capture) -> Result<KindVocabularies, ReplayError> {
    let raw = text(capture, "kinds.list")?;
    let kinds = raw
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(|word| KindWord::from(word.to_owned()))
        .collect();
    Ok(KindVocabularies(vec![KindVocabulary {
        grammar: Vec::new(),
        roots: Vec::new(),
        language: LanguageName::from(String::from("corpus")),
        kinds,
        fields: Vec::new(),
        fixed: Vec::new(),
    }]))
}

/// Restore all corpus query requests and vocabularies from `capture`.
pub(crate) fn load_inputs(capture: &Capture) -> Result<CorpusInputs, ReplayError> {
    let declared = load_named(capture)?;
    let kinds = load_kinds(capture)?;
    let roots_raw = text(capture, "roots.list")?;
    let mut rule_ids = Vec::new();
    let mut check_requests = Vec::new();
    for line in roots_raw.lines().filter(|row| !row.trim().is_empty()) {
        let mut parts = line.split('\t');
        let id = parts
            .next()
            .ok_or_else(|| ReplayError::new("missing root identity"))?;
        let file = parts
            .next()
            .ok_or_else(|| ReplayError::new("missing root path"))?;
        let frags = parts
            .next()
            .ok_or_else(|| ReplayError::new("missing root fragment list"))?;
        let catalog = catalog_from(capture, frags)?;
        let body = text(capture, file)?;
        let query = RyoQlQuery::try_from(QueryBundle {
            id: QueryView::from(file),
            text: QueryView::from(body),
            catalog: &catalog,
        })
        .map_err(|error| ReplayError::new(error.to_string()))?;
        rule_ids.push(id.to_owned());
        check_requests.push(QueryRequest {
            text: query,
            hosted: Vec::new(),
            observations: Vec::new(),
            named: declared.clone(),
        });
    }
    Ok(CorpusInputs {
        rule_ids,
        check_requests,
        declared,
        kinds,
    })
}

/// Replay case measuring the full `ValidateUseCase::validate` pipeline across all four corpora.
pub(crate) struct ValidateReplay<I>(PhantomData<I>);

/// Prepared state for [`ValidateReplay`], keeping all collaborators concrete for static dispatch.
pub(crate) struct ValidateInput<I: Instruments, C, L> {
    /// Concrete front-check service handed to `factory::ryoql` without trait-object boxing.
    check: Option<C>,
    /// Concrete plan lowering service handed to `factory::plan` without trait-object boxing.
    lower: Option<L>,
    /// Corpus language port supplying kinds and linked named declarations.
    language: Option<CorpusLanguage<I>>,
    /// Active measurement kit.
    kit: I,
    /// Requests moved into `validate` without cloning inside the timed region.
    requests: Vec<ValidateRequest>,
}

impl<I: Instruments, C, L> ValidateInput<I, C, L> {
    /// Bind corpus inputs and instruments before the replay starts.
    pub(crate) fn new(
        language: CorpusLanguage<I>,
        kit: I,
        requests: Vec<ValidateRequest>,
        check: C,
        lower: L,
    ) -> Self {
        Self {
            check: Some(check),
            lower: Some(lower),
            language: Some(language),
            kit,
            requests,
        }
    }
}
/// One independently captured output row per requested validation rule.
#[derive(Eq, PartialEq)]
pub(crate) struct RuleAnswers {
    /// Ordered rows for the current validation stage.
    pub(crate) rows: Vec<String>,
    /// Rule identifiers in request order.
    pub(crate) rule_ids: Vec<String>,
}

impl<Owner: ?Sized> Counterexample<Owner> for RuleAnswers {
    fn change(&mut self) -> Result<(), ReplayError> {
        Counterexample::<Owner>::change(&mut self.rows)
    }
}

impl<I: Instruments + 'static, C: CheckServicePort + 'static, L: LowerServicePort + 'static>
    ReplayCase<I, (I, C, L)> for ValidateReplay<I>
{
    const OPERATION: OperationId = OperationId::new("validate.validate");
    type Prepared = ValidateInput<I, C, L>;
    type Expected = RuleAnswers;
    type Output<'a>
        = Vec<Result<ValidateReport, ValidateError>>
    where
        Self::Prepared: 'a;

    fn prepare(
        capture: &Capture,
        (kit, check, lower): (I, C, L),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let inputs = load_inputs(capture)?;
        // Named declarations arrive through `CorpusLanguage::connections()` so replay covers the merge path.
        let requests: Vec<ValidateRequest> = inputs
            .check_requests
            .into_iter()
            .map(|req| ValidateRequest {
                observations: req.observations,
                text: req.text,
                named: Vec::new(),
                hosted: req.hosted,
            })
            .collect();
        if u64::try_from(requests.len()).ok()
            != Some(capture.operation_count(<Self as ReplayCase<I, (I, C, L)>>::OPERATION)?)
        {
            return Err(ReplayError::new(
                "validate query count differs from capture",
            ));
        }
        let rows = expected_lines(capture, "VALIDATE\t")?;
        let language = CorpusLanguage::new(inputs.kinds, &inputs.declared);
        Ok(Preparation {
            prepared: ValidateInput::new(language, kit, requests, check, lower),
            expected: RuleAnswers {
                rows,
                rule_ids: inputs.rule_ids,
            },
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let (Some(check), Some(lower), Some(language)) = (
            state.check.take(),
            state.lower.take(),
            state.language.take(),
        ) else {
            return Vec::new();
        };
        let validator = ryo_validate::factory::new(check, lower, language, state.kit.clone());
        std::mem::take(&mut state.requests)
            .into_iter()
            .map(|request| validator.validate(request))
            .collect()
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        if actual.len() != expected.rule_ids.len() {
            checks.check(
                "validate-verdicts",
                Err(ReplayError::new("wrong number of validation results")),
            );
            return;
        }
        let mut found = Vec::with_capacity(actual.len());
        for (rule_id, verdict) in expected.rule_ids.iter().zip(actual) {
            match verdict {
                Ok(report) => {
                    let relations = report
                        .relations
                        .iter()
                        .map(AsRef::as_ref)
                        .collect::<Vec<_>>()
                        .join(",");
                    let operators = report
                        .operators
                        .iter()
                        .map(|op| format!("{op:?}"))
                        .collect::<Vec<_>>()
                        .join(",");
                    found.push(format!(
                        "VALIDATE\t{rule_id}\tsteps={}\trelations={relations}\toperators={operators}",
                        u64::from(report.steps),
                    ));
                }
                Err(error) => found.push(format!("VALIDATE\t{rule_id}\trefused={error}")),
            }
        }
        matches_rows(checks, "validate-verdicts", &expected.rows, &found);
    }
}

/// Isolate the first complete validation call, retaining the multi-query workflow separately.
pub(crate) struct SingleValidationReplay;

impl<C: CheckServicePort + 'static, L: LowerServicePort + 'static>
    ReplayCase<RecordingKit, (RecordingKit, C, L)> for SingleValidationReplay
{
    const OPERATION: OperationId = OperationId::new("validate.single");
    type Prepared = ValidateInput<ComponentKit, C, L>;
    type Expected = RuleAnswers;
    type Output<'a> = Vec<Result<ValidateReport, ValidateError>>;

    fn prepare(
        capture: &Capture,
        (kit, check, lower): (RecordingKit, C, L),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let mut case =
            ValidateReplay::prepare(capture, (kit.at_point("validate.validate"), check, lower))?;
        if case.prepared.requests.is_empty()
            || case.expected.rows.len() != case.prepared.requests.len()
            || case.expected.rule_ids.len() != case.prepared.requests.len()
        {
            return Err(ReplayError::new(
                "validation reference must cover every query",
            ));
        }
        case.prepared.requests.truncate(1);
        case.expected.rows.truncate(1);
        case.expected.rule_ids.truncate(1);
        Ok(case)
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        ValidateReplay::run(state)
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        <ValidateReplay<ComponentKit> as ReplayCase<ComponentKit, (ComponentKit, C, L)>>::verify(
            expected, actual, checks,
        );
    }
}
