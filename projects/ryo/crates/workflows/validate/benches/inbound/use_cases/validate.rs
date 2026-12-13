//! Replay the `validate` inbound use case across all four corpora and measure paired N/4N growth.

use instrumentation::{Instruments, Off};
use ryo_language::{
    AbsenceCause, Bytes, Coverage, Expansions, FileColumn, FileId, FilePath, FileRelation,
    FileTree, KindBits, LanguageBuild, LanguageConnection, LanguageError, LanguagePort,
    LinkedNames, ManifestName, ManifestReading, NameRef, NumberedFile, NumberedReader,
    ObservedEntries, OptionalCapability, ParseConfigurationIdentity, PrimaryFileRole,
    ProjectAnswer, ProjectEngine, ProjectEntries, ProjectError, ProjectFileRows, ProjectRequest,
    ProjectToRead, ProjectUse, Recognition, Relation, Resolved, SkippedDirectory, SourcePath,
    SourceWords, Symbols, TextCarriage, UnknownName, UnknownReasons, VisitRequest, WalkEngine,
    WalkError, WalkVocabulary,
};
use ryo_operators::{CompareService, OperatorCatalogService};
use ryo_plan::lower::service::LowerEnv;
use ryo_plan::partition::service::PartitionService;
use ryo_plan::passes::service::PassesService;
use ryo_plan::{LowerParts, LowerService};
use ryo_relations::{
    CatalogService, DescriptionService, KindVocabularies, KindVocabulary, KindWord, LanguageName,
    RelationName, RowWriter, TermsService,
};
use ryo_replay::{
    Capture, ComponentKit, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase,
    ReplayError,
};
use ryo_ryoql::syntax::service::{
    query_module_catalog_try_new, query_module_source_try_new, with_modules,
};
use ryo_ryoql::{
    CheckEnv, CheckService, NamedRelationSchema, ProgramIdentityService, ProgramLineService,
    ProgramTextService, QueryModuleCatalog, QueryRequest, QuerySyntaxService, QueryTokensService,
    QueryView, RyoQlQuery, SyntaxEnv, SyntaxService,
};
use ryo_table::{CellKind, Count, ShapeColumn};
use ryo_validate::inbound::use_cases::validate::interface::ValidateUseCase as _;
use ryo_validate::inbound::use_cases::validate::service::ValidationLanguagesService;
use ryo_validate::inbound::use_cases::validate::use_case::{ValidatePorts, ValidateUseCaseImpl};
use ryo_validate::outbound::check::factory::ryoql as check_adapter;
use ryo_validate::outbound::judge::factory::plan as judge_adapter;
use ryo_validate::{ValidateError, ValidateReport, ValidateRequest};
use std::hint::black_box;
use std::marker::PhantomData;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock, PoisonError};

/// Base iteration count for paired Divan growth benchmarks; large size is `4 * BASE_INPUTS`.
pub(crate) const BASE_INPUTS: u16 = 4;

/// Distinct syntax kinds populated for paired N/4N growth benchmarks.
const GROWTH_KINDS: &[&str] = &[
    "function_item",
    "struct_item",
    "enum_item",
    "trait_item",
    "impl_item",
    "call_expression",
    "field_expression",
    "let_declaration",
];

/// Locate the multi-corpus replay subject directory.
pub(crate) fn subject_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/validate")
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

/// Zero-cost syntax environment for inner `CheckService`.
pub(crate) struct BenchSyntaxEnv;

/// Expression grammar used by the validation fixture.
type BenchExpressions = QuerySyntaxService<QueryTokensService<Off>, Off>;
/// Statement grammar used by the validation fixture.
type BenchLines = ProgramLineService<BenchExpressions, QueryTokensService<Off>, Off>;

impl SyntaxEnv for BenchSyntaxEnv {
    type Documents = ProgramTextService<BenchLines, ProgramIdentityService<Off>, Off>;
    type Instruments = Off;
}

/// Zero-cost check environment for inner `CheckService`.
pub(crate) struct BenchCheckEnv;

impl CheckEnv for BenchCheckEnv {
    type Syntax = SyntaxService<BenchSyntaxEnv>;
    type Catalog = CatalogService;
    type Operators = OperatorCatalogService<Off>;
    type Instruments = Off;
}

/// Zero-cost lowering environment for inner `LowerService`.
pub(crate) struct BenchLowerEnv;

impl LowerEnv for BenchLowerEnv {
    type Catalog = CatalogService;
    type Operators = OperatorCatalogService<Off>;
    type Expand = ryo_plan::ExpansionService<
        CatalogService,
        OperatorCatalogService<Off>,
        ryo_plan::ArgumentsService<Off>,
        ryo_plan::OperatorsService<
            ryo_plan::ArgumentsService<Off>,
            ryo_plan::ParsersService<ryo_plan::ArgumentsService<Off>, Off>,
            ryo_plan::TextOpsService<
                ryo_plan::ArgumentsService<Off>,
                ryo_plan::ParsersService<ryo_plan::ArgumentsService<Off>, Off>,
                Off,
            >,
            Off,
        >,
        Off,
    >;
    type KindCheck = ryo_plan::KindCheckService<CatalogService, CompareService<Off>, Off>;
    type Typing = ryo_plan::TypingService<CatalogService, DescriptionService, TermsService, Off>;
    type Passes = PassesService<Off>;
    type Partition = PartitionService<Off>;
    type Instruments = Off;
}

/// Build an uninstrumented production [`CheckService`].
pub(crate) fn check_service() -> CheckService<BenchCheckEnv> {
    let expressions = QuerySyntaxService::new(QueryTokensService::new(Off), Off);
    let lines = ProgramLineService::new(expressions, QueryTokensService::new(Off), Off);
    let documents = ProgramTextService::new(lines, ProgramIdentityService::new(Off), Off);
    CheckService::new(
        SyntaxService::new(documents, Off),
        CatalogService,
        OperatorCatalogService::new(ryo_operators::OperatorItems::all(), Off),
        Off,
    )
}

/// Build an uninstrumented production [`LowerService`].
pub(crate) fn lower_service() -> LowerService<BenchLowerEnv> {
    LowerService::new(LowerParts {
        catalog: CatalogService,
        operators: OperatorCatalogService::new(ryo_operators::OperatorItems::all(), Off),
        expand: {
            let arguments = ryo_plan::ArgumentsService::new(Off);
            let parsers = ryo_plan::ParsersService::new(arguments.clone(), Off);
            let text = ryo_plan::TextOpsService::new(arguments.clone(), parsers.clone(), Off);
            let calls = ryo_plan::OperatorsService::new(arguments.clone(), parsers, text, Off);
            ryo_plan::ExpansionService::new(
                CatalogService,
                OperatorCatalogService::new(ryo_operators::OperatorItems::all(), Off),
                arguments,
                calls,
                Off,
            )
        },
        kind_check: ryo_plan::KindCheckService::new(
            CatalogService,
            CompareService::new(ryo_operators::FunctionItems::all(), Off),
            Off,
        ),
        typing: ryo_plan::TypingService::new(CatalogService, DescriptionService, TermsService, Off),
        passes: PassesService::new(Off),
        partition: PartitionService::new(Off),
        instruments: Off,
    })
}

/// Minimal `NumberedReader` stub for corpus language connections.
struct CorpusReader<I>(PhantomData<I>);

impl<I: Instruments> NumberedReader for CorpusReader<I> {
    type Instruments = I;
    fn visit(
        &mut self,
        _visit: VisitRequest<'_>,
        _tree: &mut FileTree<Self::Instruments>,
        _symbols: &mut Symbols,
        _consume: &mut dyn FnMut(NumberedFile<'_, Self::Instruments>, &mut Symbols),
    ) -> Result<(), WalkError> {
        Err(WalkError::Unsupported)
    }
}

/// Walk engine stub publishing corpus-declared named relations via `named_declarations()`.
struct CorpusWalk<I> {
    /// Worker type of the replay.
    worker: PhantomData<I>,
    /// Declared named relations loaded from `named-schema.capture`.
    declarations: &'static [FileRelation],
}

impl<I: Instruments> WalkEngine for CorpusWalk<I> {
    type Instruments = I;
    fn capabilities(&self) -> Vec<OptionalCapability> {
        Vec::new()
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

    fn open(&self) -> Box<dyn NumberedReader<Instruments = Self::Instruments> + '_> {
        Box::new(CorpusReader(PhantomData))
    }

    fn projections(&self) -> &'static [Relation] {
        &[]
    }

    fn recognizes(&self, _path: SourcePath<'_>) -> Recognition {
        Recognition::Declines
    }

    fn render_support(&self) -> ryo_language::RenderSupport {
        ryo_language::RenderSupport::Unsupported
    }

    fn skips(&self) -> &'static [SkippedDirectory] {
        &[]
    }

    fn source_words(&self) -> SourceWords {
        SourceWords::Undeclared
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

/// Minimal `ProjectEngine` stub for corpus language connections.
struct CorpusProject;

impl ProjectEngine for CorpusProject {
    fn coverage(&self, _relation: Relation) -> Coverage {
        Coverage::Absent(AbsenceCause::NoManifests)
    }

    fn per_file_support(&self) -> ryo_language::PerFileSupport {
        ryo_language::PerFileSupport::Unsupported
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
        _out: &mut dyn RowWriter,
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
    /// Linked syntax kind vocabulary for the corpus.
    kinds: KindVocabularies,
    /// Linked language connections exposing corpus-declared named relations.
    connections: Vec<LanguageConnection<I>>,
}

impl<I: Instruments> CorpusLanguage<I> {
    /// Wrap `kinds` and optional declared named schemas as a [`LanguagePort`].
    pub(crate) fn new(kinds: KindVocabularies, declared: &[NamedRelationSchema]) -> Self {
        let connections = if declared.is_empty() {
            Vec::new()
        } else {
            vec![LanguageConnection::new(
                LanguageName::from(String::from("corpus")),
                LanguageBuild::from(String::from("replay")),
                CorpusWalk {
                    worker: PhantomData,
                    declarations: intern_file_relations(declared),
                },
                CorpusProject,
            )]
        };
        Self { kinds, connections }
    }
}

impl<I: Instruments> LanguagePort for CorpusLanguage<I> {
    type Instruments = I;
    fn kind_vocabularies(&self) -> KindVocabularies {
        self.kinds.clone()
    }

    fn connections(&self) -> &[LanguageConnection<Self::Instruments>] {
        &self.connections
    }

    fn linked(&self) -> LinkedNames {
        LinkedNames(Vec::new())
    }

    fn project(
        &self,
        _read: &ProjectToRead<'_>,
        _symbols: &mut Symbols,
        _writer: &mut dyn RowWriter,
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
        return query_module_catalog_try_new([])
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
            query_module_source_try_new(QueryView::from(id), QueryView::from(body))
                .map_err(|error| ReplayError::new(error.to_string()))
        })
        .collect::<Result<Vec<_>, _>>()?;
    query_module_catalog_try_new(fragments).map_err(|error| ReplayError::new(error.to_string()))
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
        let query = with_modules(QueryView::from(file), QueryView::from(body), &catalog)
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
pub(crate) struct ValidateInput<I: Instruments> {
    /// Concrete front-check service handed to `factory::ryoql` without trait-object boxing.
    check: Option<CheckService<BenchCheckEnv>>,
    /// Concrete plan lowering service handed to `factory::plan` without trait-object boxing.
    lower: Option<LowerService<BenchLowerEnv>>,
    /// Corpus language port supplying kinds and linked named declarations.
    language: Option<CorpusLanguage<I>>,
    /// Active measurement kit.
    kit: I,
    /// Requests moved into `validate` without cloning inside the timed region.
    requests: Vec<ValidateRequest>,
}

/// One independently captured output row per requested validation rule.
#[derive(Eq, PartialEq)]
pub(crate) struct RuleAnswers {
    /// Ordered rows for the current validation stage.
    pub(crate) rows: Vec<String>,
    /// Rule identifiers in request order.
    pub(crate) rule_ids: Vec<String>,
}

impl<Owner: ?Sized> ryo_replay::Counterexample<Owner> for RuleAnswers {
    fn change(&mut self) -> Result<(), ReplayError> {
        ryo_replay::Counterexample::<Owner>::change(&mut self.rows)
    }
}

impl<I: Instruments + 'static> ReplayCase<I> for ValidateReplay<I> {
    const OPERATION: OperationId = OperationId::new("validate.validate");
    type Prepared = ValidateInput<I>;
    type Expected = RuleAnswers;
    type Output<'a>
        = Vec<Result<ValidateReport, ValidateError>>
    where
        Self::Prepared: 'a;

    fn prepare(
        capture: &Capture,
        kit: I,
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
        if u64::try_from(requests.len()).ok() != Some(capture.operation_count(Self::OPERATION)?) {
            return Err(ReplayError::new(
                "validate query count differs from capture",
            ));
        }
        let rows = expected_lines(capture, "VALIDATE\t")?;
        let language = CorpusLanguage::new(inputs.kinds, &inputs.declared);
        Ok(Preparation {
            prepared: ValidateInput {
                check: Some(check_service()),
                lower: Some(lower_service()),
                language: Some(language),
                kit,
                requests,
            },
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
        let validator = ValidateUseCaseImpl::<ValidatePorts<_, _, _, _>>::new(
            check_adapter(check, state.kit.clone()),
            judge_adapter(lower, state.kit.clone()),
            ValidationLanguagesService::new(language, state.kit.clone()),
            state.kit.clone(),
        );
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

/// Measure [`ValidateUseCaseImpl::validate`] across `size` distinct queries for paired N/4N growth.
pub(crate) fn validate_growth(
    bencher: divan::Bencher<'_, '_>,
    size: u16,
) -> Result<(), Box<dyn std::error::Error>> {
    let mut template_requests = Vec::with_capacity(usize::from(size));
    for index in 0..usize::from(size) {
        let kind = GROWTH_KINDS
            .get(index % GROWTH_KINDS.len())
            .copied()
            .ok_or("GROWTH_KINDS is non-empty")?;
        let source = format!(
            "let nodes_{index} = select id, kind from \"syntax-tree\" where kind = \"{kind}\";\nemit nodes_{index} subject id key(id);",
        );
        let query = RyoQlQuery::try_from(QueryView::from(source.as_str()))?;
        template_requests.push(ValidateRequest {
            observations: Vec::new(),
            text: query,
            named: Vec::new(),
            hosted: Vec::new(),
        });
    }
    let kinds = KindVocabularies(vec![KindVocabulary {
        language: LanguageName::from(String::from("growth")),
        kinds: GROWTH_KINDS
            .iter()
            .map(|word| KindWord::from((*word).to_owned()))
            .collect(),
        fields: Vec::new(),
        fixed: Vec::new(),
    }]);
    let validator = ValidateUseCaseImpl::<ValidatePorts<_, _, _, _>>::new(
        check_adapter(check_service(), Off),
        judge_adapter(lower_service(), Off),
        ValidationLanguagesService::new(CorpusLanguage::new(kinds, &[]), Off),
        Off,
    );
    bencher
        .with_inputs(|| template_requests.clone())
        .bench_local_values(|requests| {
            for request in requests {
                let verdict = validator.validate(black_box(request));
                drop(black_box(verdict));
            }
        });
    Ok(())
}

/// Isolate the first complete validation call, retaining the multi-query workflow separately.
pub(crate) struct SingleValidationReplay;

impl ReplayCase<RecordingKit> for SingleValidationReplay {
    const OPERATION: OperationId = OperationId::new("validate.single");
    type Prepared = ValidateInput<ComponentKit>;
    type Expected = RuleAnswers;
    type Output<'a> = Vec<Result<ValidateReport, ValidateError>>;

    fn prepare(
        capture: &Capture,
        kit: RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let mut case = ValidateReplay::prepare(capture, kit.at_point("validate.validate"))?;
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
        ValidateReplay::<ComponentKit>::verify(expected, actual, checks);
    }
}
