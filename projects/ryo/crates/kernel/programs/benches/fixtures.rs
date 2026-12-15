//! Shared corpus restoration, production service builders, and oracle checks for programs.
use instrumentation::{Instruments, Off};
use ryo_operators::{
    CompareService, KernelsService, OperatorCatalogService, PrepareService, RuleOrdinal,
};
use ryo_plan::lower::service::LowerEnv;
use ryo_plan::partition::service::PartitionService;
use ryo_plan::passes::service::PassesService;
use ryo_plan::{ArgumentsService, OperatorsService, ParsersService, TextOpsService};
use ryo_plan::{
    LowerParts, LowerService,
    lower::types::{
        BindingNumber, BindingSlice, DeclaredShape, RuleId, RuleRole, WorkerRule, WrittenText,
    },
    partition::types::RuleCut,
};
use ryo_programs::load::service::{LoadEnv, LoadService};
use ryo_programs::{LinkedLanguage, LoadRequest, LoadedRules, PackSource, RuleSource};
use ryo_relations::{
    CatalogService, DescriptionService, TermsService,
    description::types::{KindVocabulary, KindWord, LanguageName},
};
use ryo_replay::{Capture, OracleChecks, ReplayError};
use ryo_ryoql::ryo_ql_syntax::service::{
    query_module_catalog_try_new, query_module_source_try_new,
};
use ryo_ryoql::{
    ParseService, QueryModuleCatalog, QueryText, RuleText, RyoQlSyntaxEnv, RyoQlSyntaxService,
};
use ryo_table::table::{
    schema::Shape,
    types::{CellKind, Count, ShapeColumn},
};
use std::marker::PhantomData;
use std::path::{Path, PathBuf};

/// Locate the multi-corpus replay subject directory.
pub(crate) fn subject_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/load")
}

/// Borrow the UTF-8 text of one verified capture file.
pub(crate) fn text<'a>(capture: &'a Capture, name: &str) -> Result<&'a str, ReplayError> {
    str::from_utf8(capture.file(name)?).map_err(|error| ReplayError::new(error.to_string()))
}

/// Syntax environment with zero-cost instrumentation for benchmarks and replay.
pub(crate) struct BenchSyntaxEnv;

impl RyoQlSyntaxEnv for BenchSyntaxEnv {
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

/// Production [`LowerEnv`] with zero-cost instrumentation so replay records only program points.
pub(crate) struct BenchLowerEnv {
    /// Source of relation descriptions.
    catalog: CatalogService,
    /// Operators available for logical merging.
    operators: OperatorCatalogService<Off>,
    /// Recorder for merge and normalization.
    instruments: Off,
}

impl LowerEnv for BenchLowerEnv {
    type Expand = ryo_plan::ExpansionService<
        CatalogService,
        OperatorCatalogService<Off>,
        ArgumentsService<Off>,
        OperatorsService<
            ArgumentsService<Off>,
            ParsersService<ArgumentsService<Off>, Off>,
            TextOpsService<ArgumentsService<Off>, ParsersService<ArgumentsService<Off>, Off>, Off>,
            Off,
        >,
        Off,
    >;
    type KindCheck = ryo_plan::KindCheckService<CatalogService, CompareService<Off>, Off>;
    type Typing = ryo_plan::TypingService<
        CatalogService,
        DescriptionService,
        TermsService,
        ryo_plan::factory::QuerySessions<Off>,
    >;
    type Passes = PassesService<Off>;
    type Partition = PartitionService<Off>;
    type Instruments = Off;
}

impl ryo_plan::lower::interface::MergeSessionsServicePort for BenchLowerEnv {
    fn merge(&self) -> impl ryo_plan::lower::interface::MergeServicePort {
        let normalization = ryo_plan::factory::new(&self.instruments).canonical();
        ryo_plan::factory::new((
            &self.catalog,
            &self.operators,
            &self.instruments,
            normalization,
        ))
        .merge()
    }
}

/// Production [`LoadEnv`] wiring real domain collaborators over measuring adapter `I`.
pub(crate) struct BenchLoadEnv<I, D>(PhantomData<(I, D)>);

impl<I: Instruments, D: ryo_symbols::intern::interface::InternServicePort<Instruments = I>> LoadEnv
    for BenchLoadEnv<I, D>
{
    type Dictionaries = D;
    type Parse = ParseService<RyoQlSyntaxService<BenchSyntaxEnv>, Off>;
    type Lower = LowerService<BenchLowerEnv>;
    type Prepare = PrepareService<KernelsService<CompareService<Off>, Off, D>, Off, D>;
    type Terms = TermsService;
    type Instruments = I;
}

/// Construct the production [`LowerService`] with zero-cost instrumentation.
pub(crate) fn build_lower() -> LowerService<BenchLowerEnv> {
    ryo_plan::factory::new(LowerParts {
        sessions: BenchLowerEnv {
            catalog: CatalogService,
            operators: OperatorCatalogService::new(ryo_operators::OperatorItems::all(), Off),
            instruments: Off,
        },
        expand: {
            let arguments = ArgumentsService::new(Off);
            let parsers = ParsersService::new(arguments.clone(), Off);
            let text = TextOpsService::new(arguments.clone(), parsers.clone(), Off);
            let calls = OperatorsService::new(arguments.clone(), parsers, text, Off);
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
        typing: ryo_plan::factory::new((
            CatalogService,
            DescriptionService,
            TermsService,
            ryo_plan::factory::QuerySessions(Off),
        ))
        .typing(),
        passes: PassesService::new(Off),
        partition: PartitionService::new(Off),
        instruments: Off,
    })
    .lower()
}

/// Construct the production [`LoadService`] over measuring adapter `kit`.
pub(crate) fn build_loader<I>(kit: I) -> impl ryo_programs::Load
where
    I: Instruments,
{
    let parse = ParseService::new(
        RyoQlSyntaxService::<BenchSyntaxEnv>::new(
            ryo_ryoql::ProgramTextService::new(
                ryo_ryoql::ProgramLineService::new(
                    ryo_ryoql::QuerySyntaxService::new(
                        ryo_ryoql::QueryTokensService::new(Off),
                        Off,
                    ),
                    ryo_ryoql::QueryTokensService::new(Off),
                    Off,
                ),
                ryo_ryoql::ProgramIdentityService::new(Off),
                Off,
            ),
            Off,
        ),
        Off,
    );
    let dictionaries = ryo_symbols::factory::new(kit.clone());
    let prepare = PrepareService::new(
        KernelsService::new(
            &OperatorCatalogService::new(ryo_operators::OperatorItems::all(), Off),
            CompareService::new(ryo_operators::FunctionItems::all(), Off),
            dictionaries.clone(),
            Off,
        ),
        dictionaries.clone(),
        Off,
    );
    LoadService::<BenchLoadEnv<I, _>>::new(
        parse,
        build_lower(),
        prepare,
        TermsService,
        dictionaries,
        kit,
    )
}

/// Restored multi-corpus workload for [`LoadService`] and [`ryo_programs::BindService`] replay.
pub(crate) struct CorpusInputs {
    /// Shared module catalog parsed once per load.
    pub modules: QueryModuleCatalog,
    /// Rule identifiers in ordinal order.
    pub rule_ids: Vec<RuleId>,
    /// Display rule names in ordinal order.
    pub rule_names: Vec<String>,
    /// Rule query texts in ordinal order.
    pub rule_texts: Vec<RuleText>,
    /// Rule ordinals (`0..rules.len()`).
    pub ordinals: Vec<RuleOrdinal>,
    /// Linked language facts (kind vocabulary and declared relation shapes).
    pub language: LinkedLanguage,
    /// Worker rule bindings requesting each loaded rule in ordinal order.
    pub workers: Vec<WorkerRule>,
}

/// Load a module catalog from a tab-separated inventory file, or `-` for empty.
fn catalog_from(capture: &Capture, list_path: &str) -> Result<QueryModuleCatalog, ReplayError> {
    if list_path == "-" {
        return query_module_catalog_try_new([])
            .map_err(|error| ReplayError::new(error.to_string()));
    }
    let fragments = text(capture, list_path)?
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|row| {
            let (id, path) = row
                .split_once('\t')
                .ok_or_else(|| ReplayError::new("missing fragment identity or path"))?;
            query_module_source_try_new(id.into(), text(capture, path)?.into())
                .map_err(|error| ReplayError::new(error.to_string()))
        })
        .collect::<Result<Vec<_>, _>>()?;
    query_module_catalog_try_new(fragments).map_err(|error| ReplayError::new(error.to_string()))
}

/// Load optional language-declared relation shapes from `named-schema.capture`.
fn load_declared(capture: &Capture) -> Result<Vec<DeclaredShape>, ReplayError> {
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
                other => return Err(ReplayError::new(format!("unexpected column kind {other}"))),
            };
            Ok(ShapeColumn {
                name: name.to_owned().into(),
                kind,
            })
        })
        .collect::<Result<Vec<_>, ReplayError>>()?;
    Ok(vec![DeclaredShape {
        name: String::from("indent-region").into(),
        shape: Shape::from(columns),
    }])
}

/// Restore the full corpus pack, linked language, and worker bindings from `capture`.
pub(crate) fn load_inputs(capture: &Capture) -> Result<CorpusInputs, ReplayError> {
    let kinds = text(capture, "kinds.list")?
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(|word| KindWord::from(word.to_owned()))
        .collect();
    let vocabulary = KindVocabulary {
        language: LanguageName::from(String::from("corpus")),
        kinds,
        fields: Vec::new(),
        fixed: Vec::new(),
    };
    let declares = load_declared(capture)?;
    let modules = catalog_from(capture, "fragments.list")?;
    let (mut rule_ids, mut rule_names, mut rule_texts, mut ordinals, mut workers) =
        (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for (index, line) in text(capture, "roots.list")?
        .lines()
        .filter(|row| !row.trim().is_empty())
        .enumerate()
    {
        let mut parts = line.split('\t');
        let id = parts
            .next()
            .ok_or_else(|| ReplayError::new("missing root identity"))?;
        let file = parts
            .next()
            .ok_or_else(|| ReplayError::new("missing root path"))?;
        let rule_id = RuleId::try_from(WrittenText::from(id.to_owned()))
            .map_err(|error| ReplayError::new(error.to_string()))?;
        let ordinal = RuleOrdinal::from(
            u32::try_from(index).map_err(|error| ReplayError::new(error.to_string()))?,
        );
        rule_ids.push(rule_id);
        rule_names.push(id.to_owned());
        rule_texts.push(RuleText::Written(QueryText::from(
            text(capture, file)?.to_owned(),
        )));
        ordinals.push(ordinal);
        workers.push(WorkerRule {
            rule: ordinal,
            given: Vec::new(),
            binding: BindingNumber(Count::from(index)),
            slice: BindingSlice::Ordinary,
        });
    }
    Ok(CorpusInputs {
        modules,
        rule_ids,
        rule_names,
        rule_texts,
        ordinals,
        language: LinkedLanguage {
            vocabulary,
            supplies: Vec::new(),
            declares,
        },
        workers,
    })
}

/// Generate `size` independent `select` rules for growth benchmarks.
pub(crate) fn generate_rules(size: u32) -> Result<CorpusInputs, ReplayError> {
    let count = usize::try_from(size).unwrap_or(0);
    let mut rule_ids = Vec::with_capacity(count);
    let mut rule_names = Vec::with_capacity(count);
    let mut rule_texts = Vec::with_capacity(count);
    let mut ordinals = Vec::with_capacity(count);
    let mut workers = Vec::with_capacity(count);
    for index in 0..size {
        let name = format!("rule_{index}");
        let id = RuleId::try_from(WrittenText::from(name.clone()))
            .map_err(|err| ReplayError::new(format!("invalid generated rule id: {err}")))?;
        let ordinal = RuleOrdinal::from(index);
        rule_ids.push(id);
        rule_names.push(name);
        rule_texts.push(RuleText::Written(QueryText::from(
            "let rows = select id, file, span from \"function\";\nemit rows subject file key(span);"
                .to_owned(),
        )));
        ordinals.push(ordinal);
        workers.push(WorkerRule {
            rule: ordinal,
            given: Vec::new(),
            binding: BindingNumber(Count::from(usize::try_from(index).unwrap_or(0))),
            slice: BindingSlice::Ordinary,
        });
    }
    let modules = query_module_catalog_try_new(std::iter::empty())
        .map_err(|err| ReplayError::new(format!("invalid empty catalog: {err}")))?;
    Ok(CorpusInputs {
        modules,
        rule_ids,
        rule_names,
        rule_texts,
        ordinals,
        language: LinkedLanguage {
            vocabulary: KindVocabulary {
                language: LanguageName::from(String::from("alpha")),
                kinds: Vec::new(),
                fields: Vec::new(),
                fixed: Vec::new(),
            },
            supplies: Vec::new(),
            declares: Vec::new(),
        },
        workers,
    })
}

/// Execute one [`LoadService::load`] call over `inputs`.
pub(crate) fn run_corpus_load(
    loader: &impl ryo_programs::Load,
    inputs: &CorpusInputs,
) -> LoadedRules {
    let sources: Vec<RuleSource<'_>> = inputs
        .rule_ids
        .iter()
        .zip(&inputs.rule_texts)
        .zip(&inputs.ordinals)
        .map(|((id, body), &ordinal)| RuleSource {
            rule: id,
            role: RuleRole::Emits,
            text: body,
            parameters: &[],
            observes: &[],
            ordinal,
            tables: &[],
        })
        .collect();
    let packs = [PackSource {
        modules: &inputs.modules,
        rules: &sources,
    }];
    loader.load(LoadRequest {
        packs: &packs,
        hosted: &[],
        languages: std::slice::from_ref(&inputs.language),
    })
}

/// Format a [`RuleCut`] deterministically for oracle verification.
pub(crate) fn format_cut(cut: &RuleCut) -> String {
    match cut {
        RuleCut::FileLocal => String::from("file-local"),
        RuleCut::ProjectOnly => String::from("project-only"),
        RuleCut::Split(split) => format!("split:{}", split.crossing.len()),
    }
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

/// Record an ordered-line oracle check without debug formatting.
pub(crate) fn matches_rows(
    checks: &mut OracleChecks,
    name: &str,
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
                found.join(" | ")
            )))
        },
    );
}

/// Keep every rule and its identity but change which worker can execute the first rule.
pub(crate) fn change_rule_cut(rows: &mut [String]) -> Result<(), ReplayError> {
    let row = rows
        .first_mut()
        .ok_or_else(|| ReplayError::new("no admitted rule to challenge"))?;
    let (before, after) = row
        .split_once("\tcut=")
        .ok_or_else(|| ReplayError::new("missing program cut"))?;
    let (cut, rest) = after
        .split_once('\t')
        .ok_or_else(|| ReplayError::new("missing rule fields"))?;
    let wrong = if cut == "file-local" {
        "project-only"
    } else {
        "file-local"
    };
    *row = format!("{before}\tcut={wrong}\t{rest}");
    Ok(())
}
