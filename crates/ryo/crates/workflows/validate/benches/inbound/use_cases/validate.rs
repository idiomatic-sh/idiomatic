//! Replay the `validate` inbound use case across all four corpora and measure paired N/4N growth.

use instrumentation::{Instruments, Off};
use ryo_language::{
    FilePath, LanguageConnection, LanguageError, LanguagePort, LinkedNames, ManifestReading,
    ProjectAnswer, ProjectEntries, ProjectToRead, Symbols, UnknownReasons,
};
use ryo_operators::{CompareService, OperatorCatalogService};
use ryo_plan::LowerService;
use ryo_plan::lower::service::LowerEnv;
use ryo_plan::partition::service::PartitionService;
use ryo_plan::passes::service::PassesService;
use ryo_relations::{
    CatalogService, DescriptionService, KindVocabularies, KindVocabulary, KindWord, LanguageName,
    RowWriter, TermsService,
};
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use ryo_ryoql::syntax::service::{
    query_module_catalog_try_new, query_module_source_try_new, with_modules,
};
use ryo_ryoql::{
    CheckEnv, CheckService, NamedRelationSchema, QueryModuleCatalog, QueryRequest, QueryView,
    RyoQlQuery, SyntaxEnv, SyntaxService,
};
use ryo_table::{CellKind, ShapeColumn};
use ryo_validate::inbound::use_cases::validate::interface::ValidateUseCase as _;
use ryo_validate::inbound::use_cases::validate::use_case::{ValidateEnv, ValidateUseCaseImpl};
use ryo_validate::outbound::check::factory::ryoql as check_adapter;
use ryo_validate::outbound::check::interface::CheckPort;
use ryo_validate::outbound::judge::factory::plan as judge_adapter;
use ryo_validate::outbound::judge::interface::JudgePort;
use ryo_validate::{ValidateError, ValidateReport, ValidateRequest};
use std::hint::black_box;
use std::marker::PhantomData;
use std::path::{Path, PathBuf};

/// Base iteration count for paired Divan growth benchmarks; large size is `4 * BASE_INPUTS`.
pub(crate) const BASE_INPUTS: u16 = 4;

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

impl SyntaxEnv for BenchSyntaxEnv {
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
    type Compare = CompareService<Off>;
    type Catalog = CatalogService;
    type Description = DescriptionService;
    type Terms = TermsService;
    type Operators = OperatorCatalogService<Off>;
    type Passes = PassesService<Off>;
    type Partition = PartitionService<Off>;
    type Instruments = Off;
}

/// Build an uninstrumented production [`CheckService`].
pub(crate) fn check_service() -> CheckService<BenchCheckEnv> {
    CheckService::new(
        SyntaxService::new(Off),
        CatalogService,
        OperatorCatalogService::new(Off),
        Off,
    )
}

/// Build an uninstrumented production [`LowerService`].
pub(crate) fn lower_service() -> LowerService<BenchLowerEnv> {
    LowerService::new(
        CompareService::new(Off),
        CatalogService,
        DescriptionService,
        TermsService,
        OperatorCatalogService::new(Off),
        PassesService::new(Off),
        PartitionService::new(Off),
        Off,
    )
}

/// Language port carrying one corpus's syntax kind vocabulary.
pub(crate) struct CorpusLanguage {
    /// Linked syntax kind vocabulary for the corpus.
    kinds: KindVocabularies,
}

impl CorpusLanguage {
    /// Wrap `kinds` as a [`LanguagePort`].
    pub(crate) const fn new(kinds: KindVocabularies) -> Self {
        Self { kinds }
    }
}

impl LanguagePort for CorpusLanguage {
    fn kind_vocabularies(&self) -> KindVocabularies {
        self.kinds.clone()
    }

    fn connections(&self) -> &[LanguageConnection] {
        &[]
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
    /// Front-check requests matching `rule_ids`.
    pub check_requests: Vec<QueryRequest>,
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

/// Load optional declared named relation schemas from `named-schema.capture`.
fn load_named(capture: &Capture) -> Result<Vec<NamedRelationSchema>, ReplayError> {
    let Ok(raw) = text(capture, "named-schema.capture") else {
        return Ok(Vec::new());
    };
    if raw.trim().is_empty() {
        return Ok(Vec::new());
    }
    let columns = raw
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| {
            let (name, kind_text) = line
                .split_once('\t')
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
            Ok(ShapeColumn {
                name: name.to_owned().into(),
                kind,
            })
        })
        .collect::<Result<Vec<_>, ReplayError>>()?;
    let schema = NamedRelationSchema {
        name: String::from("indent-region").into(),
        columns,
    };
    Ok(vec![schema])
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
    let named = load_named(capture)?;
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
            named: named.clone(),
        });
    }
    Ok(CorpusInputs {
        rule_ids,
        check_requests,
        kinds,
    })
}

/// Concrete `ValidateEnv` for `ValidateReplay<I>`.
pub(crate) struct ValidateBenchEnv<C, J, I>(PhantomData<(C, J, I)>);

impl<C: CheckPort, J: JudgePort, I: Instruments> ValidateEnv for ValidateBenchEnv<C, J, I> {
    type Check = C;
    type Judge = J;
    type Language = CorpusLanguage;
    type Instruments = I;
}

/// Local newtype erasing the opaque `impl CheckPort` return type for replay storage.
pub(crate) struct DynCheck(Box<dyn CheckPort>);

impl CheckPort for DynCheck {
    fn check(
        &self,
        request: QueryRequest,
    ) -> Result<ryo_ryoql::CheckedQuery, ryo_ryoql::CheckError> {
        self.0.check(request)
    }

    fn summary(&self, checked: &ryo_ryoql::CheckedQuery) -> ryo_ryoql::QuerySummary {
        self.0.summary(checked)
    }

    fn locate(
        &self,
        checked: &ryo_ryoql::CheckedQuery,
        word: QueryView<'_>,
    ) -> ryo_ryoql::Attribution {
        self.0.locate(checked, word)
    }
}

/// Local newtype erasing the opaque `impl JudgePort` return type for replay storage.
pub(crate) struct DynJudge(Box<dyn JudgePort>);

impl JudgePort for DynJudge {
    fn judge(
        &self,
        checked: &ryo_ryoql::CheckedQuery,
        kinds: &KindVocabularies,
    ) -> Result<ryo_plan::JudgedQuery, ryo_plan::PlanError> {
        self.0.judge(checked, kinds)
    }
}

/// Replay case measuring the full `ValidateUseCase::validate` pipeline across all four corpora.
pub(crate) struct ValidateReplay<I>(PhantomData<I>);

/// Prepared state for [`ValidateReplay`].
pub(crate) struct ValidateInput<I: Instruments> {
    /// Composed validator wired with the active measuring kit.
    validator: ValidateUseCaseImpl<ValidateBenchEnv<DynCheck, DynJudge, I>>,
    /// Requests to validate during the timed run.
    requests: Vec<ValidateRequest>,
}

/// Expected oracle rows for [`ValidateReplay`].
pub(crate) struct ValidateExpected {
    /// Expected `VALIDATE` rows.
    rows: Vec<String>,
    /// Rule identifiers in request order.
    rule_ids: Vec<String>,
}

impl<I: Instruments + 'static> ReplayCase<I> for ValidateReplay<I> {
    const OPERATION: OperationId = OperationId::new("validate.validate");
    type Prepared = ValidateInput<I>;
    type Expected = ValidateExpected;
    type Output<'a>
        = Vec<Result<ValidateReport, ValidateError>>
    where
        Self::Prepared: 'a;

    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let inputs = load_inputs(capture)?;
        let requests: Vec<ValidateRequest> = inputs
            .check_requests
            .into_iter()
            .map(|req| ValidateRequest {
                observations: req.observations,
                text: req.text,
                named: req.named,
                hosted: req.hosted,
            })
            .collect();
        if u64::try_from(requests.len()).ok() != Some(capture.operation_count(Self::OPERATION)?) {
            return Err(ReplayError::new(
                "validate query count differs from capture",
            ));
        }
        let rows = expected_lines(capture, "VALIDATE\t")?;
        let validator = ValidateUseCaseImpl::new(
            DynCheck(Box::new(check_adapter(check_service(), kit.clone()))),
            DynJudge(Box::new(judge_adapter(lower_service(), kit.clone()))),
            CorpusLanguage::new(inputs.kinds),
            kit,
        );
        Ok(Preparation {
            prepared: ValidateInput {
                validator,
                requests,
            },
            expected: ValidateExpected {
                rows,
                rule_ids: inputs.rule_ids,
            },
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        state
            .requests
            .iter()
            .cloned()
            .map(|request| state.validator.validate(request))
            .collect()
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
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

/// Measure [`ValidateUseCaseImpl::validate`] across `size` queries for paired N/4N growth.
pub(crate) fn validate_growth(
    bencher: divan::Bencher<'_, '_>,
    size: u16,
) -> Result<(), Box<dyn std::error::Error>> {
    let query = RyoQlQuery::try_from(QueryView::from(
        "let nodes = select id, kind from \"syntax-tree\" where kind = \"function_item\";\nemit nodes subject id key(id);",
    ))?;
    let request = ValidateRequest {
        observations: Vec::new(),
        text: query,
        named: Vec::new(),
        hosted: Vec::new(),
    };
    let check = DynCheck(Box::new(check_adapter(check_service(), Off)));
    let judge = DynJudge(Box::new(judge_adapter(lower_service(), Off)));
    let validator = ValidateUseCaseImpl::<ValidateBenchEnv<_, _, _>>::new(
        check,
        judge,
        CorpusLanguage::new(KindVocabularies(Vec::new())),
        Off,
    );
    bencher.bench_local(|| {
        for _iteration in 0..size {
            let verdict = validator.validate(black_box(request.clone()));
            drop(black_box(verdict));
        }
    });
    Ok(())
}
