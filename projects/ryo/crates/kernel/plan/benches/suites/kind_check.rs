//! Restore multi-corpus inputs, construct lowering services, and replay syntax kind vocabulary checks.

use crate::builder::matches_rows;
use instrumentation::{Instruments, Off};
use ryo_operators::{CompareService, OperatorCatalogService, RuleOrdinal};
use ryo_plan::lower::service::LowerEnv;
use ryo_plan::partition::service::PartitionService;
use ryo_plan::passes::service::PassesService;
use ryo_plan::{
    DeclaredShape, LowerParts, LowerRequest, LowerService, LowerServicePort as _, PackPrograms,
    PackRule, Plan, PlanError, RuleContext, RuleId, RuleRole, WrittenText,
};
use ryo_relations::{
    CatalogService, DescriptionService, KindVocabularies, KindVocabulary, KindWord, LanguageName,
    TermsService,
};
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use ryo_ryoql::syntax::service::{
    query_module_catalog_try_new, query_module_source_try_new, with_modules,
};
use ryo_ryoql::{
    DocumentSyntaxEnv, DocumentSyntaxService, NamedRelationSchema, Parse as _, ParseService,
    QueryModuleCatalog, QueryRequest, QuerySourceId, QueryText, QueryView, RuleProgram, RuleText,
};
use ryo_table::{CellKind, Shape, ShapeColumn};
use std::marker::PhantomData;
use std::path::{Path, PathBuf};

/// Locate the multi-corpus replay subject directory.
pub(crate) fn subject_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/lower")
}

/// Locate the authenticated Django input manifest used by Divan growth benchmarks.
pub(crate) fn manifest() -> PathBuf {
    Capture::manifest(&subject_dir().join("django"))
}

/// Borrow the UTF-8 text of one verified capture file.
pub(crate) fn text<'a>(capture: &'a Capture, name: &str) -> Result<&'a str, ReplayError> {
    str::from_utf8(capture.file(name)?).map_err(|error| ReplayError::new(error.to_string()))
}

/// Restored plan-lowering workload for one corpus capture.
pub(crate) struct CorpusInputs {
    /// Compatible pack containing all corpus rules and shared parsed fragments.
    pub pack: PackPrograms,
    /// Rule identifiers in ordinal order.
    pub rule_ids: Vec<String>,
    /// Declared non-catalog relation shapes.
    pub declared: Vec<DeclaredShape>,
    /// Syntax kind vocabulary for the corpus.
    pub kinds: KindVocabularies,
    /// Root query requests for front checking and typed judgment.
    pub requests: Vec<QueryRequest>,
}

/// Concrete [`LowerEnv`] wiring real domain collaborators over `I`.
pub(crate) struct Environment<I>(PhantomData<I>);

impl<I> LowerEnv for Environment<I>
where
    I: Instruments,
{
    type Catalog = CatalogService;
    type Operators = OperatorCatalogService<Off>;
    type Expand = crate::suites::FixtureExpansion<I>;
    type KindCheck = ryo_plan::KindCheckService<CatalogService, CompareService<Off>, I>;
    type Typing = ryo_plan::TypingService<CatalogService, DescriptionService, TermsService, I>;
    type Passes = PassesService<I>;
    type Partition = PartitionService<I>;
    type Instruments = I;
}

/// Syntax environment with zero-cost instrumentation for fixture preparation.
pub(crate) struct PrepSyntaxEnv;

impl DocumentSyntaxEnv for PrepSyntaxEnv {
    type Documents = ryo_ryoql::ProgramTextService<
        ryo_ryoql::ProgramLineService<
            ryo_ryoql::QuerySyntaxService<
                ryo_ryoql::QueryTokensService<Self::Instruments>,
                Self::Instruments,
            >,
            ryo_ryoql::QueryTokensService<Self::Instruments>,
            Self::Instruments,
        >,
        ryo_ryoql::ProgramIdentityService<Self::Instruments>,
        Self::Instruments,
    >;
    type Instruments = Off;
}

/// Construct the production [`LowerService`] over the supplied measuring kit.
pub(crate) fn service<I>(kit: I) -> LowerService<Environment<I>>
where
    I: Instruments,
{
    LowerService::new(LowerParts {
        catalog: CatalogService,
        operators: OperatorCatalogService::new(ryo_operators::OperatorItems::all(), Off),
        expand: crate::suites::build_expansion(
            CatalogService,
            OperatorCatalogService::new(ryo_operators::OperatorItems::all(), Off),
            kit.clone(),
        ),
        kind_check: ryo_plan::KindCheckService::new(
            CatalogService,
            CompareService::new(ryo_operators::FunctionItems::all(), Off),
            kit.clone(),
        ),
        typing: ryo_plan::TypingService::new(
            CatalogService,
            DescriptionService,
            TermsService,
            kit.clone(),
        ),
        passes: PassesService::new(kit.clone()),
        partition: PartitionService::new(kit.clone()),
        instruments: kit,
    })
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
            query_module_source_try_new(id.into(), body.into())
                .map_err(|error| ReplayError::new(error.to_string()))
        })
        .collect::<Result<Vec<_>, _>>()?;
    query_module_catalog_try_new(fragments).map_err(|error| ReplayError::new(error.to_string()))
}

/// Load any optional declared named relation schema from `named-schema.capture`.
fn load_declared(
    capture: &Capture,
) -> Result<(Vec<DeclaredShape>, Vec<NamedRelationSchema>), ReplayError> {
    let Ok(raw) = text(capture, "named-schema.capture") else {
        return Ok((Vec::new(), Vec::new()));
    };
    if raw.trim().is_empty() {
        return Ok((Vec::new(), Vec::new()));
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
    let declared = vec![DeclaredShape {
        name: String::from("indent-region").into(),
        shape: Shape::from(columns.clone()),
    }];
    let schema = NamedRelationSchema {
        name: String::from("indent-region").into(),
        columns,
    };
    Ok((declared, vec![schema]))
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

/// Parse and restore the full corpus pack, vocabulary, and query requests from `capture`.
pub(crate) fn load_inputs(capture: &Capture) -> Result<CorpusInputs, ReplayError> {
    let (declared, named) = load_declared(capture)?;
    let kinds = load_kinds(capture)?;
    let roots_raw = text(capture, "roots.list")?;
    let mut roots = Vec::new();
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
        roots.push((id.to_owned(), file.to_owned(), frags.to_owned()));
    }
    let parser = ParseService::new(
        DocumentSyntaxService::<PrepSyntaxEnv>::new(grammar(), Off),
        Off,
    );
    let shared_catalog = catalog_from(capture, "fragments.list")?;
    let parsed_modules = parser
        .modules(&shared_catalog)
        .map_err(|error| ReplayError::new(error.to_string()))?;

    let mut rule_texts = Vec::with_capacity(roots.len());
    let mut requests = Vec::with_capacity(roots.len());
    let mut rule_ids = Vec::with_capacity(roots.len());
    for (id, file, frags) in &roots {
        let body = text(capture, file)?;
        rule_texts.push(RuleText::Written(QueryText::from(body.to_owned())));
        let modules = catalog_from(capture, frags)?;
        requests.push(QueryRequest {
            text: with_modules(id.as_str().into(), body.into(), &modules)
                .map_err(|error| ReplayError::new(error.to_string()))?,
            named: named.clone(),
            hosted: Vec::new(),
            observations: Vec::new(),
        });
        rule_ids.push(id.clone());
    }
    let text_refs: Vec<&RuleText> = rule_texts.iter().collect();
    let parsed_rules = parser.rules(&text_refs);
    let mut pack_rules = Vec::with_capacity(roots.len());
    for (index, ((id, _, _), program)) in roots.into_iter().zip(parsed_rules).enumerate() {
        let rule_id = RuleId::try_from(WrittenText::from(id.clone()))
            .map_err(|error| ReplayError::new(error.to_string()))?;
        let ordinal = RuleOrdinal::from(
            u32::try_from(index).map_err(|error| ReplayError::new(error.to_string()))?,
        );
        pack_rules.push(PackRule {
            rule: rule_id,
            source: QuerySourceId::from(QueryView::from(id.as_str())),
            program,
            role: RuleRole::Emits,
            ordinal,
            context: RuleContext::default(),
        });
    }
    Ok(CorpusInputs {
        pack: PackPrograms {
            rules: pack_rules,
            fragments: parsed_modules,
        },
        rule_ids,
        declared,
        kinds,
        requests,
    })
}

/// Restore the default Django corpus inputs for Divan growth measurements.
pub(crate) fn default_inputs() -> Result<CorpusInputs, ReplayError> {
    load_inputs(&Capture::load(&manifest())?)
}

/// Extract expected oracle lines starting with `prefix` from `expected.capture`.
pub(crate) fn expected_lines(capture: &Capture, prefix: &str) -> Result<Vec<String>, ReplayError> {
    let lines: Vec<String> = text(capture, "expected.capture")?
        .lines()
        .filter(|line| line.starts_with(prefix))
        .map(str::to_owned)
        .collect();
    if lines.is_empty() {
        return Err(ReplayError::new(format!(
            "missing expected oracle rows with prefix {prefix}"
        )));
    }
    Ok(lines)
}

/// Replay case verifying known and unknown syntax kind verdicts through [`LowerService::lower`].
pub(crate) struct KindCheckReplay<I>(PhantomData<I>);

/// Prepared state for [`KindCheckReplay`].
pub(crate) struct KindCheckInput<I>
where
    I: Instruments,
{
    /// Lowering service bound to the active recording kit.
    service: LowerService<Environment<I>>,
    /// Restored corpus inputs with populated syntax kind vocabulary.
    inputs: CorpusInputs,
    /// Empty syntax kind vocabulary used to exercise unknown-kind refusal.
    empty_kinds: KindVocabularies,
}

impl<I> ReplayCase<I> for KindCheckReplay<I>
where
    I: Instruments,
{
    const OPERATION: OperationId = OperationId::new("plan.kind_check");
    type Prepared = KindCheckInput<I>;
    type Expected = Vec<String>;
    type Output<'a>
        = (Plan, Plan)
    where
        Self::Prepared: 'a;

    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let inputs = load_inputs(capture)?;
        if capture.operation_count(Self::OPERATION)? != 2_u64 {
            return Err(ReplayError::new(
                "expected two kind-check load operations (known and empty vocabulary)",
            ));
        }
        let expected = expected_lines(capture, "KIND_CHECK\t")?;
        Ok(Preparation {
            prepared: KindCheckInput {
                service: service(kit),
                inputs,
                empty_kinds: KindVocabularies(Vec::new()),
            },
            expected,
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let known = state.service.lower(LowerRequest {
            packs: std::slice::from_ref(&state.inputs.pack),
            hosted: &[],
            declared: &state.inputs.declared,
            kinds: &state.inputs.kinds,
        });
        let empty = state.service.lower(LowerRequest {
            packs: std::slice::from_ref(&state.inputs.pack),
            hosted: &[],
            declared: &state.inputs.declared,
            kinds: &state.empty_kinds,
        });
        (known, empty)
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        let (known, empty) = actual;
        let unknown_kind_refusals = empty
            .unplanned
            .iter()
            .filter(|entry| matches!(entry.reason, PlanError::UnknownKind(_)))
            .count();
        let found = vec![format!(
            "KIND_CHECK\tknown_planned={}\tknown_unplanned={}\tempty_planned={}\tempty_unknown_kind={unknown_kind_refusals}",
            known.rules.len(),
            known.unplanned.len(),
            empty.rules.len(),
        )];
        matches_rows(checks, "kind-check-known-and-unknown", expected, &found);
    }
}

/// Identify the first unsatisfied word of the primary rule with no linked vocabulary.
pub(crate) struct UnknownKindReplay;

impl ReplayCase<ryo_replay::RecordingKit> for UnknownKindReplay {
    const OPERATION: OperationId = OperationId::new("plan.unknown-kind");
    type Prepared = (
        LowerService<Environment<ryo_replay::ComponentKit>>,
        CorpusInputs,
    );
    type Expected = Vec<String>;
    type Output<'a> = Plan;

    fn prepare(
        capture: &Capture,
        kit: ryo_replay::RecordingKit,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let mut inputs = load_inputs(capture)?;
        inputs.pack.rules.truncate(1);
        inputs.kinds.0.clear();
        Ok(Preparation {
            expected: expected_lines(capture, "UNKNOWN_KIND\t")?,
            prepared: (service(kit.at_point("plan.kind_check")), inputs),
        })
    }

    fn run((planner, inputs): &mut Self::Prepared) -> Self::Output<'_> {
        planner.lower(LowerRequest {
            packs: std::slice::from_ref(&inputs.pack),
            declared: &inputs.declared,
            hosted: &[],
            kinds: &inputs.kinds,
        })
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        let mut found = Vec::new();
        if actual.rules.is_empty()
            && let [refused] = actual.unplanned.as_slice()
            && let PlanError::UnknownKind(fault) = &refused.reason
        {
            found.push(format!(
                "UNKNOWN_KIND\t{}\tword={}\tlanguages={}",
                u32::from(refused.rule),
                fault.word.as_ref(),
                fault.languages.len()
            ));
        }
        matches_rows(checks, "first-unrecognized-kind", expected, &found);
    }
}

/// Replace only the primary root, preserving all linked fragments and declarations.
pub(crate) fn control_inputs(capture: &Capture, path: &str) -> Result<CorpusInputs, ReplayError> {
    control_pack(capture, &[path])
}

/// Parse just the requested control programs from their authenticated inputs.
pub(crate) fn control_programs(
    capture: &Capture,
    paths: &[&str],
) -> Result<Vec<RuleProgram>, ReplayError> {
    let parser = ParseService::new(
        DocumentSyntaxService::<PrepSyntaxEnv>::new(grammar(), Off),
        Off,
    );
    let roots = paths
        .iter()
        .map(|path| {
            text(capture, path).map(|source| RuleText::Written(QueryText::from(source.to_owned())))
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(parser.rules(&roots.iter().collect::<Vec<_>>()))
}

/// Replace the captured roots in order, keeping the corpus fragments and vocabulary.
pub(crate) fn control_pack(capture: &Capture, paths: &[&str]) -> Result<CorpusInputs, ReplayError> {
    let mut inputs = load_inputs(capture)?;
    if inputs.pack.rules.len() < paths.len() {
        return Err(ReplayError::new(
            "control pack exceeds the captured root count",
        ));
    }
    let programs = control_programs(capture, paths)?;
    inputs.pack.rules.truncate(paths.len());
    inputs.rule_ids.truncate(paths.len());
    for (rule, program) in inputs.pack.rules.iter_mut().zip(programs) {
        rule.program = program;
    }
    Ok(inputs)
}

/// Load the control module in isolation so the root has a single fragment instance.
pub(crate) fn fragment_inputs(capture: &Capture) -> Result<CorpusInputs, ReplayError> {
    let mut inputs = control_inputs(capture, "controls/invoke.ryoql")?;
    let parser = ParseService::new(
        DocumentSyntaxService::<PrepSyntaxEnv>::new(grammar(), Off),
        Off,
    );
    let catalog = catalog_from(capture, "controls/module.list")?;
    inputs.pack.fragments = parser
        .modules(&catalog)
        .map_err(|error| ReplayError::new(error.to_string()))?;
    Ok(inputs)
}

/// Wire the grammar for this fixture.
pub(crate) const fn grammar() -> <PrepSyntaxEnv as DocumentSyntaxEnv>::Documents {
    ryo_ryoql::ProgramTextService::new(
        ryo_ryoql::ProgramLineService::new(
            ryo_ryoql::QuerySyntaxService::new(ryo_ryoql::QueryTokensService::new(Off), Off),
            ryo_ryoql::QueryTokensService::new(Off),
            Off,
        ),
        ryo_ryoql::ProgramIdentityService::new(Off),
        Off,
    )
}
