//! Minimal in-memory rule/program builders for screen-on vs screen-off parity tests.

use crate::screen::concepts::clauses::service::ClausesService;
use crate::screen::concepts::cost::service::PriceService;
use crate::screen::concepts::evaluate::service::WitnessRunService;
use crate::screen::interface::Screen as _;
use crate::screen::service::{ScreenEnv, ScreenService};
use crate::screen::types::{
    Availability, Numbering, Offered, RelationOffer, ScreenLanguage, ScreenRequirements,
    ScreenTarget, Screens,
};
use instrumentation::Off;
use ryo_language::{IdentifierTest, LanguageNumber, SourceWords, WordForm};
use ryo_operators::{
    Comparator, CompareService, CountMark, ExpressionColumn, Function, FunctionCall,
    KernelsService, LiteralText, OperatorCall, OperatorCatalogService, PlanConstant,
    PlanExpression, Prepare as _, PrepareService, ProbeMark, RowComparison, RowCondition,
    RuleOrdinal, SelectArguments, SelectSource, SelectedColumns, SourceAlias, StepNumber,
    StepScope,
};
use ryo_plan::lower::service::LowerEnv;
use ryo_plan::partition::service::PartitionService;
use ryo_plan::passes::service::PassesService;
use ryo_plan::{
    BindingNumber, BindingSlice, EmitSubject, Lower as _, LowerService, Plan, PlanEmit,
    PlanRelation, PlannedRule, RelationSource, RuleCut, RuleEmit, RuleSlice, WorkerRule,
};
use ryo_programs::{
    Admission, AdmittedRule, BindEntry, BoundEmit, BoundPrograms, BoundRule, HostFiles,
    HostSlicing, InputSource, InventoryNeed, LayoutUse, LoadEntry, Programs, RuleReads, TreeNeed,
};
use ryo_relations::{
    Catalog as _, CatalogService, DescriptionService, Expansions, Relation, TermsService,
};
use ryo_symbols::{Dictionary, FrozenDictionary, Intern as _, TextBytes};
use ryo_table::{CellWord, ColumnName, ColumnNumber, Count, NameText, Shape, ShapeColumn};
use ryo_tree::Presence;
use std::collections::HashMap;

pub(super) struct ParityEnv;
impl ScreenEnv for ParityEnv {
    type Price = PriceService<Off>;
    type Clauses = ClausesService<Off>;
    type WitnessRun = WitnessRunService<Off>;
    type Compare = CompareService<Off>;
    type Catalog = CatalogService;
    type Description = DescriptionService;
    type Instruments = Off;
}

struct ParityLowerEnv;
impl LowerEnv for ParityLowerEnv {
    type Compare = CompareService<Off>;
    type Catalog = CatalogService;
    type Description = DescriptionService;
    type Terms = TermsService;
    type Operators = OperatorCatalogService<Off>;
    type Passes = PassesService<Off>;
    type Partition = PartitionService<Off>;
    type Instruments = Off;
}

pub(super) const KINDS: [&str; 4] = ["blank", "root", "function", "call"];

struct ParityIdentifiers;
impl IdentifierTest for ParityIdentifiers {
    fn classify(&self, texts: &[NameText<'_>], out: &mut [WordForm]) {
        for (word, slot) in texts.iter().zip(out.iter_mut()) {
            let text: &str = (*word).into();
            *slot = if !text.is_empty()
                && text
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
            {
                WordForm::Identifier
            } else {
                WordForm::NotIdentifier
            };
        }
    }
}
static PARITY_IDENTIFIERS: ParityIdentifiers = ParityIdentifiers;

pub(super) fn col(name: &str) -> ColumnName {
    ColumnName::from(name.to_owned())
}

pub(super) fn new_screen_service() -> ScreenService<ParityEnv> {
    ScreenService::<ParityEnv>::new(
        PriceService::new(Off),
        ClausesService::new(Off),
        WitnessRunService::new(Off),
        CompareService::new(Off),
        CatalogService,
        DescriptionService,
        Off,
    )
}

pub(super) fn local_rule(ordinal: u32, steps: Vec<OperatorCall>, emit_step: usize) -> PlannedRule {
    let scopes = vec![StepScope::PerFile; steps.len()];
    PlannedRule {
        rule: RuleOrdinal::from(ordinal),
        steps,
        emit: RuleEmit::Written(PlanEmit {
            step: StepNumber::from(emit_step),
            subject: EmitSubject::from("file".to_owned()),
            key: vec![col("span")],
            subject_column: ColumnNumber::from(0_u32),
        }),
        cut: RuleCut::FileLocal,
        slice: RuleSlice::Unsliced,
        scopes,
    }
}

pub(super) fn col_fn(function: Function, name: &str, lit: &str) -> PlanExpression {
    PlanExpression::Call(FunctionCall {
        function,
        arguments: vec![
            PlanExpression::Column(ExpressionColumn {
                column: col(name),
                alias: SourceAlias::Unwritten,
            }),
            PlanExpression::Literal(PlanConstant::Text(LiteralText::from(lit.to_owned()))),
        ],
    })
}

pub(super) fn col_eq(name: &str, lit: &str) -> PlanExpression {
    PlanExpression::Compare(RowComparison {
        comparator: Comparator::Equal,
        left: Box::new(PlanExpression::Column(ExpressionColumn {
            column: col(name),
            alias: SourceAlias::Unwritten,
        })),
        right: Box::new(PlanExpression::Literal(PlanConstant::Text(
            LiteralText::from(lit.to_owned()),
        ))),
    })
}

pub(super) fn sel(from: usize, columns: SelectedColumns, condition: RowCondition) -> OperatorCall {
    OperatorCall::Select(SelectArguments {
        sources: vec![SelectSource {
            step: StepNumber::from(from),
            alias: SourceAlias::Unwritten,
        }],
        columns,
        condition,
        probe: ProbeMark::Unmarked,
        count: CountMark::Unmarked,
    })
}

fn intern_kinds(dict: &mut Dictionary) -> Vec<CellWord> {
    KINDS
        .iter()
        .map(|kind| {
            CellWord::from(u64::from(u32::from(
                dict.intern(TextBytes::from(kind.as_bytes())),
            )))
        })
        .collect()
}

fn bind_merged_entries(
    plan: &Plan,
    merged: &ryo_operators::PreparedProgram,
    step_nodes: &ryo_plan::StepNodes,
) -> Vec<BindEntry> {
    let mut bind_entries = Vec::new();
    for (idx, rule) in plan.rules.iter().enumerate() {
        let binding = BindingNumber(Count::from(idx));
        let RuleEmit::Written(emit_info) = &rule.emit else {
            continue;
        };
        let emit_node = ryo_plan::lower::service::node(step_nodes, binding, emit_info.step);
        let out_shape = ryo_operators::prepare::service::shape(merged, emit_node);
        let subject = ryo_table::table::service::column_number(out_shape, NameText::from("file"))
            .unwrap_or(ColumnNumber::from(0_u32));
        let span_col = ryo_table::table::service::column_number(out_shape, NameText::from("span"))
            .unwrap_or(ColumnNumber::from(1_u32));
        bind_entries.push(BindEntry {
            rule: rule.rule,
            binding,
            result: Ok(BoundRule {
                emit: BoundEmit {
                    node: emit_node,
                    subject,
                    key: vec![span_col].into_boxed_slice(),
                },
                cut: RuleCut::FileLocal,
                reads: RuleReads {
                    filled: Box::new([]),
                    declared: Box::new([]),
                    tree: vec![TreeNeed::Words].into_boxed_slice(),
                    hosted: Box::new([]),
                },
                crossings: Box::new([]),
            }),
        });
    }
    bind_entries
}

pub(super) fn build_and_bind(
    rules: Vec<PlannedRule>,
) -> (Programs, BoundPrograms, Dictionary, Vec<CellWord>) {
    let lower = LowerService::<ParityLowerEnv>::new(
        CompareService::new(Off),
        CatalogService,
        DescriptionService,
        TermsService,
        OperatorCatalogService::new(Off),
        PassesService::new(Off),
        PartitionService::new(Off),
        Off,
    );
    let prepare = PrepareService::new(KernelsService::new(CompareService::new(Off), Off), Off);
    let shape = Shape::from(
        CatalogService
            .columns(Relation::SyntaxTree)
            .iter()
            .map(|&column| ShapeColumn {
                name: col(<&str>::from(CatalogService.column_name(column))),
                kind: CatalogService.kind(column),
            })
            .collect::<Vec<_>>(),
    );
    let indices: HashMap<RuleOrdinal, Count> = rules
        .iter()
        .enumerate()
        .map(|(idx, item)| (item.rule, Count::from(idx)))
        .collect();
    let plan = Plan {
        relations: vec![PlanRelation {
            name: ryo_relations::RelationName::from("syntax-tree".to_owned()),
            source: RelationSource::Catalog(Relation::SyntaxTree),
            shape,
        }],
        rules,
        unplanned: Vec::new(),
        indices,
    };
    let mut dict = ryo_symbols::intern::service::layer(&FrozenDictionary::default());
    let absent = dict.reserve(TextBytes::from(b"".as_slice()));
    let load_kinds = intern_kinds(&mut dict);
    let (mut entries, mut worker_rules) = (Vec::new(), Vec::new());
    for (idx, rule) in plan.rules.iter().enumerate() {
        let wr = WorkerRule {
            rule: rule.rule,
            given: Vec::new(),
            binding: BindingNumber(Count::from(idx)),
            slice: BindingSlice::Ordinary,
        };
        let prepared = lower.logical(&plan, core::slice::from_ref(&wr), |logical, _| {
            prepare
                .prepare(logical, &load_kinds, &mut dict)
                .expect("prepare rule")
        });
        entries.push(LoadEntry {
            rule: rule.rule,
            result: Ok(AdmittedRule {
                plan: prepared,
                bases: Box::new([]),
                hosted: Box::new([]),
                admission: Admission {
                    file_cells: HostFiles::Unkeyed,
                    sliced_host: HostSlicing::Unsliced,
                    file_inventory: InventoryNeed::Unneeded,
                    layout: LayoutUse::Unproved,
                },
                coverage: Vec::new(),
            }),
        });
        worker_rules.push(wr);
    }
    let frozen = ryo_symbols::intern::service::freeze(dict);
    let mut owner_dict = ryo_symbols::intern::service::layer(&frozen);
    let kind_words = intern_kinds(&mut owner_dict);
    let (merged, step_nodes) = lower.logical(&plan, &worker_rules, |logical, nodes| {
        let prepared = prepare
            .prepare(logical, &kind_words, &mut owner_dict)
            .expect("prepare merged");
        (prepared, nodes)
    });
    let bind_entries = bind_merged_entries(&plan, &merged, &step_nodes);
    let programs = ryo_programs::programs(frozen, absent, vec![plan], entries);
    let bound = ryo_programs::bound_programs(
        merged,
        step_nodes,
        vec![InputSource::Filled(Relation::SyntaxTree)],
        bind_entries,
    );
    (programs, bound, owner_dict, kind_words)
}

pub(super) fn prepare_claimed_screens(
    service: &ScreenService<ParityEnv>,
    programs: &Programs,
    bound: &BoundPrograms,
    admitted: &[RuleOrdinal],
    owner_dict: &mut Dictionary,
) -> Screens {
    let kind_names: Vec<NameText<'static>> =
        KINDS.iter().map(|&kind| NameText::from(kind)).collect();
    let offers = [RelationOffer {
        relation: Relation::SyntaxTree,
        offered: Offered {
            numbered: Numbering::Numbered,
            expands: Expansions::Excluded,
            available: Availability::Available,
            absent: Presence::Absent,
        },
    }];
    let lang = ScreenLanguage {
        language: LanguageNumber::from(0_u32),
        kinds: &kind_names,
        fields: &[],
        words: SourceWords::Declared {
            identifier: &PARITY_IDENTIFIERS,
            columns: &[],
        },
        relations: &offers,
    };
    let reqs = ScreenRequirements::default();
    service.prepare_screens(
        programs,
        &reqs,
        bound,
        admitted,
        ScreenTarget::Claimed(&lang),
        owner_dict,
    )
}
