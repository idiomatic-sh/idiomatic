//! Core `Programs`, `BoundPrograms`, `Plan`, and `BindService` builders shared by contract and allocation suites.

use instrumentation::{Instruments, Off};
use ryo_operators::{
    CompareService, CountMark, ExpressionColumn, Function, FunctionCall, KernelsService,
    LiteralText, OperatorCall, OperatorCatalogService, PlanConstant, PlanExpression, PlanNodeId,
    Prepare as _, PrepareService, ProbeMark, RelationInput, RowCondition, RuleOrdinal,
    SelectArguments, SelectSource, SelectedColumns, SharedExpression, SourceAlias, StepNumber,
    StepScope,
};
use ryo_plan::lower::service::{LowerEnv, LowerParts};
use ryo_plan::partition::service::PartitionService;
use ryo_plan::passes::service::PassesService;
use ryo_plan::{ArgumentsService, OperatorsService, ParsersService, TextOpsService};
use ryo_plan::{
    LowerService,
    lower::interface::Lower as _,
    lower::types::{
        BindingNumber, BindingSlice, EmitSubject, Plan, PlanEmit, PlanRelation, PlannedRule,
        RelationSource, RuleEmit, WorkerRule,
    },
    partition::types::{RuleCut, RuleSlice},
};
use ryo_programs::bind::service::BindEnv;
use ryo_programs::{
    Admission, AdmittedRule, Bind as _, BindLanguage, BindRequest, BindService, BoundPrograms,
    HostFiles, HostSlicing, InventoryNeed, LayoutUse, LinkedLanguage, LoadEntry, ProgramBase,
    Programs, RelationSupply, RuleCoverage, Supply,
};
use ryo_relations::{
    CatalogService, DescriptionService, TermsService,
    catalog::interface::Catalog as _,
    catalog::types::{FactForm, Relation},
    description::types::{KindVocabulary, KindWord, LanguageName, RelationName},
};
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_symbols::lookup::types::TextBytes;
use ryo_table::table::{
    schema::{ColumnNumber, Shape},
    types::{CellWord, ColumnName, Count, ShapeColumn},
};
use std::borrow::Cow;

/// Shared `LowerEnv` + `BindEnv` wired to `I` instrumentation.
pub(crate) struct BuilderEnv<I> {
    /// Source of relation descriptions.
    catalog: CatalogService,
    /// Operators available for logical merging.
    operators: OperatorCatalogService<Off>,
    /// Recorder for merge and normalization.
    instruments: I,
}

impl<I> LowerEnv for BuilderEnv<I>
where
    I: Instruments + Clone,
{
    type Expand = ryo_plan::ExpansionService<
        CatalogService,
        OperatorCatalogService<Off>,
        ArgumentsService<I>,
        OperatorsService<
            ArgumentsService<I>,
            ParsersService<ArgumentsService<I>, I>,
            TextOpsService<ArgumentsService<I>, ParsersService<ArgumentsService<I>, I>, I>,
            I,
        >,
        I,
    >;
    type KindCheck = ryo_plan::KindCheckService<CatalogService, CompareService<Off>, I>;
    type Typing = ryo_plan::TypingService<
        CatalogService,
        DescriptionService,
        TermsService,
        ryo_plan::factory::QuerySessions<I>,
    >;
    type Passes = PassesService<Off>;
    type Partition = PartitionService<Off>;
    type Instruments = I;
}

impl<I> ryo_plan::lower::interface::MergeSessionsServicePort for BuilderEnv<I>
where
    I: Instruments + Clone,
{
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

/// Bind a lowered program with the selected dictionary services.
pub(crate) struct BindFixture<I, D, O>(std::marker::PhantomData<(I, D, O)>);
impl<
    I,
    D: ryo_symbols::intern::interface::InternServicePort<Instruments = I>,
    O: ryo_symbols::intern::interface::InternServicePort<Instruments = Off>,
> BindEnv for BindFixture<I, D, O>
where
    I: Instruments + Clone,
{
    type Dictionaries = D;
    type Lower = LowerService<BuilderEnv<I>>;
    type Prepare = PrepareService<KernelsService<CompareService<Off>, Off, O>, Off, O>;
    type Catalog = CatalogService;
    type Instruments = I;
}

/// Builds a real `LowerService` with `instruments`.
pub(crate) fn lower_service<I>(instruments: I) -> LowerService<BuilderEnv<I>>
where
    I: Instruments + Clone,
{
    ryo_plan::factory::new(LowerParts {
        sessions: BuilderEnv {
            catalog: CatalogService,
            operators: OperatorCatalogService::new(ryo_operators::OperatorItems::all(), Off),
            instruments: instruments.clone(),
        },
        expand: {
            let arguments = ArgumentsService::new(instruments.clone());
            let parsers = ParsersService::new(arguments.clone(), instruments.clone());
            let text = TextOpsService::new(arguments.clone(), parsers.clone(), instruments.clone());
            let calls =
                OperatorsService::new(arguments.clone(), parsers, text, instruments.clone());
            ryo_plan::ExpansionService::new(
                CatalogService,
                OperatorCatalogService::new(ryo_operators::OperatorItems::all(), Off),
                arguments,
                calls,
                instruments.clone(),
            )
        },
        kind_check: ryo_plan::KindCheckService::new(
            CatalogService,
            CompareService::new(ryo_operators::FunctionItems::all(), Off),
            instruments.clone(),
        ),
        typing: ryo_plan::factory::new((
            CatalogService,
            DescriptionService,
            TermsService,
            ryo_plan::factory::QuerySessions(instruments.clone()),
        ))
        .typing(),
        passes: PassesService::new(Off),
        partition: PartitionService::new(Off),
        instruments,
    })
    .lower()
}

/// Builds a real `PrepareService` with `Off` instrumentation.
pub(crate) fn prepare_service() -> PrepareService<
    KernelsService<
        CompareService<Off>,
        Off,
        impl ryo_symbols::intern::interface::InternServicePort<Instruments = Off>,
    >,
    Off,
    impl ryo_symbols::intern::interface::InternServicePort<Instruments = Off>,
> {
    prepare_with(ryo_symbols::factory::new(Off))
}
fn prepare_with<O>(words: O) -> PrepareService<KernelsService<CompareService<Off>, Off, O>, Off, O>
where
    O: ryo_symbols::intern::interface::InternServicePort<Instruments = Off>,
{
    PrepareService::new(
        KernelsService::new(
            &OperatorCatalogService::new(ryo_operators::OperatorItems::all(), Off),
            CompareService::new(ryo_operators::FunctionItems::all(), Off),
            words.clone(),
            Off,
        ),
        words,
        Off,
    )
}

/// Builds a real `BindService` backed by real `LowerService` and `PrepareService`.
pub(crate) fn bind_service<I>(
    instruments: I,
) -> BindService<
    BindFixture<
        I,
        impl ryo_symbols::intern::interface::InternServicePort<Instruments = I>,
        impl ryo_symbols::intern::interface::InternServicePort<Instruments = Off>,
    >,
>
where
    I: Instruments + Clone,
{
    bind_with(
        instruments.clone(),
        ryo_symbols::factory::new(instruments),
        ryo_symbols::factory::new(Off),
    )
}
/// Bind with the scan fixture services.
pub(crate) fn bind_with<I, D, O>(
    instruments: I,
    words: D,
    kernels: O,
) -> BindService<BindFixture<I, D, O>>
where
    D: ryo_symbols::intern::interface::InternServicePort<Instruments = I>,
    O: ryo_symbols::intern::interface::InternServicePort<Instruments = Off>,
    I: Instruments + Clone,
{
    BindService::new(
        lower_service(instruments.clone()),
        prepare_with(kernels),
        CatalogService,
        words,
        instruments,
    )
}

/// Builds a `Shape` matching every column of catalog `relation`.
pub(crate) fn catalog_shape(relation: Relation) -> Shape {
    let cols: Vec<ShapeColumn> = CatalogService
        .columns(relation)
        .iter()
        .map(|&column| ShapeColumn {
            name: ColumnName::from(<&str>::from(CatalogService.column_name(column)).to_owned()),
            kind: CatalogService.kind(column),
        })
        .collect();
    Shape::from(cols)
}

/// Builds a `PlanRelation` for catalog `relation` with its exact catalog schema.
pub(crate) fn catalog_plan_relation(relation: Relation) -> PlanRelation {
    PlanRelation {
        name: RelationName::from(<&str>::from(CatalogService.name(relation)).to_owned()),
        source: RelationSource::Catalog(relation),
        shape: catalog_shape(relation),
    }
}

/// Builds a `Base` operator call for relation slot `slot`.
pub(crate) fn base(slot: u32) -> OperatorCall {
    OperatorCall::Base(RelationInput::from(slot))
}

/// Builds a `Select` operator call over `step` keeping all columns under `condition`.
pub(crate) fn select_where(step: usize, condition: PlanExpression) -> OperatorCall {
    OperatorCall::Select(SelectArguments {
        sources: vec![SelectSource {
            step: StepNumber::from(step),
            alias: SourceAlias::Unwritten,
        }],
        columns: SelectedColumns::All,
        condition: RowCondition::Tested(SharedExpression::from(condition)),
        probe: ProbeMark::Unmarked,
        count: CountMark::Unmarked,
    })
}

/// Builds `glob_any(col, pattern)` expression for literal text domains and word clauses.
pub(crate) fn col_glob_any(col: &str, pattern: &str) -> PlanExpression {
    PlanExpression::Call(FunctionCall {
        function: Function::GlobAny,
        arguments: vec![
            PlanExpression::Column(ExpressionColumn {
                column: ColumnName::from(col.to_owned()),
                alias: SourceAlias::Unwritten,
            }),
            PlanExpression::Literal(PlanConstant::Text(LiteralText::from(pattern.to_owned()))),
        ],
    })
}

/// Builds a `PlannedRule` with file-local scope emitting `emit_step`.
pub(crate) fn local_planned_rule(
    rule: u32,
    steps: Vec<OperatorCall>,
    emit_step: usize,
    subject: &str,
    subject_col: u32,
    key_cols: &[&str],
) -> PlannedRule {
    let scopes = vec![StepScope::PerFile; steps.len()];
    PlannedRule {
        rule: RuleOrdinal::from(rule),
        steps,
        emit: RuleEmit::Written(PlanEmit {
            step: StepNumber::from(emit_step),
            subject: EmitSubject::from(subject.to_owned()),
            key: key_cols
                .iter()
                .map(|name| ColumnName::from((*name).to_owned()))
                .collect(),
            subject_column: ColumnNumber::from(subject_col),
        }),
        cut: RuleCut::FileLocal,
        slice: RuleSlice::Unsliced,
        scopes,
    }
}

/// Builds a whole-project cross-file `PlannedRule` (uncut, cross-file emit).
pub(crate) fn project_planned_rule(
    rule: u32,
    steps: Vec<OperatorCall>,
    emit_step: usize,
    subject: &str,
    subject_col: u32,
    key_cols: &[&str],
) -> PlannedRule {
    let scopes = vec![StepScope::CrossFile; steps.len()];
    PlannedRule {
        rule: RuleOrdinal::from(rule),
        steps,
        emit: RuleEmit::Written(PlanEmit {
            step: StepNumber::from(emit_step),
            subject: EmitSubject::from(subject.to_owned()),
            key: key_cols
                .iter()
                .map(|name| ColumnName::from((*name).to_owned()))
                .collect(),
            subject_column: ColumnNumber::from(subject_col),
        }),
        cut: RuleCut::ProjectOnly,
        slice: RuleSlice::Unsliced,
        scopes,
    }
}

/// Interns `kind_names` into `dict` and returns a `Cow<'static, [CellWord]>` slice.
pub(crate) fn intern_kind_words(
    dict: &mut ryo_symbols::intern::types::Dictionary,
    kind_names: &[&str],
) -> Cow<'static, [CellWord]> {
    let dictionaries = ryo_symbols::factory::new(Off);
    Cow::Owned(
        kind_names
            .iter()
            .map(|name| {
                CellWord::from(u64::from(u32::from(
                    dictionaries.intern(dict, TextBytes::from(name.as_bytes())),
                )))
            })
            .collect(),
    )
}

/// Assembles a `LoadEntry` from an already-prepared `PreparedProgram`.
pub(crate) fn make_load_entry(
    rule: RuleOrdinal,
    prepared: ryo_operators::PreparedProgram,
    relations: &[PlanRelation],
    emit_scope: StepScope,
) -> LoadEntry {
    let bases: Vec<ProgramBase> = relations
        .iter()
        .enumerate()
        .map(|(idx, rel)| ProgramBase {
            name: rel.name.clone(),
            input: RelationInput::from(u32::try_from(idx).unwrap_or(u32::MAX)),
            node: PlanNodeId::from(u32::try_from(idx).unwrap_or(u32::MAX)),
        })
        .collect();
    let reads: Vec<RelationName> = relations.iter().map(|rel| rel.name.clone()).collect();
    LoadEntry {
        rule,
        result: Ok(AdmittedRule {
            plan: prepared,
            bases: bases.into_boxed_slice(),
            hosted: Box::new([]),
            admission: Admission {
                file_cells: HostFiles::Unkeyed,
                sliced_host: HostSlicing::Unsliced,
                file_inventory: InventoryNeed::Unneeded,
                layout: LayoutUse::Unproved,
            },
            coverage: vec![(
                BindingSlice::Ordinary,
                RuleCoverage {
                    emit: emit_scope,
                    frontiers: Box::new([]),
                    reads: reads.into_boxed_slice(),
                    negative_file: Box::new([]),
                    negative_project: Box::new([]),
                },
            )],
        }),
    }
}

/// Compiles uncut (`FileLocal` / `ProjectOnly`) `rules` into real `Programs`.
pub(crate) fn build_programs(
    relations: &[PlanRelation],
    rules: &[PlannedRule],
    kind_names: &[&str],
) -> Programs {
    let dict_service = ryo_symbols::factory::new(Off);
    let mut dict = dict_service.layer(&FrozenDictionary::default());
    let absent = dict_service.reserve(&mut dict, TextBytes::from(&b""[..]));
    let kind_words = intern_kind_words(&mut dict, kind_names);
    let plan = Plan {
        indices: rules
            .iter()
            .enumerate()
            .map(|(idx, item)| (item.rule, Count::from(idx)))
            .collect(),
        relations: relations.to_vec(),
        rules: rules.to_vec(),
        unplanned: Vec::new(),
    };
    let lower = lower_service(Off);
    let prepare = prepare_service();
    let mut entries = Vec::with_capacity(rules.len());
    for planned in rules {
        let emit_scope = match &planned.cut {
            RuleCut::Split(cut) => cut.emit,
            RuleCut::ProjectOnly => StepScope::CrossFile,
            RuleCut::FileLocal => StepScope::PerFile,
        };
        let worker = [WorkerRule {
            rule: planned.rule,
            binding: BindingNumber(Count::from(0_usize)),
            slice: BindingSlice::Ordinary,
            given: Vec::new(),
        }];
        let prepared = lower.logical(&plan, &worker, |logical, _step_nodes| {
            prepare
                .prepare(logical, &kind_words, &mut dict)
                .unwrap_or_else(|err| panic!("prepare rule {:?} failed: {err}", planned.rule))
        });
        entries.push(make_load_entry(
            planned.rule,
            prepared,
            relations,
            emit_scope,
        ));
    }
    let frozen = dict_service.freeze(dict);
    ryo_programs::load::service::programs(frozen, absent, vec![plan], entries)
}

/// Builds a `LinkedLanguage` supplying `relations` and `kind_names` for `BindService`.
pub(crate) fn linked_language(
    name: &str,
    kind_names: &[&str],
    relations: &[Relation],
) -> LinkedLanguage {
    LinkedLanguage {
        vocabulary: KindVocabulary {
            language: LanguageName::from(name.to_owned()),
            kinds: kind_names
                .iter()
                .map(|kind| KindWord::from((*kind).to_owned()))
                .collect(),
            fields: Vec::new(),
            fixed: Vec::new(),
        },
        supplies: relations
            .iter()
            .map(|&relation| RelationSupply {
                relation,
                supply: match CatalogService.fact_form(relation) {
                    FactForm::NodeTable(_) => Supply::Tree,
                    FactForm::Filled { .. } => Supply::Filled,
                },
            })
            .collect(),
        declares: Vec::new(),
    }
}

/// Binds `rules` of `programs` against `language` using the real `BindService`.
pub(crate) fn bind_programs(
    programs: &Programs,
    language: Option<&LinkedLanguage>,
    kind_names: &[&str],
    rules: &[(u32, usize)],
) -> (BoundPrograms, ryo_symbols::intern::types::Dictionary) {
    let mut dict =
        ryo_symbols::factory::new(Off).layer(ryo_programs::load::service::symbols(programs));
    let kind_words = intern_kind_words(&mut dict, kind_names);
    let workers: Vec<WorkerRule> = rules
        .iter()
        .map(|&(rule, binding)| WorkerRule {
            rule: RuleOrdinal::from(rule),
            binding: BindingNumber(Count::from(binding)),
            slice: BindingSlice::Ordinary,
            given: Vec::new(),
        })
        .collect();
    let request = BindRequest {
        language: match language {
            Some(lang) => BindLanguage::Claimed(lang),
            None => BindLanguage::Unclaimed,
        },
        bindings: &workers,
        kind_words: &kind_words,
    };
    let bound = bind_service(Off).bind(programs, request, &mut dict);
    (bound, dict)
}
