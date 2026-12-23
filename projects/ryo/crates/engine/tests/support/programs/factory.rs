//! Core `Programs`, `BoundPrograms`, `Plan`, and `BindServicePort` builders shared by contract and allocation suites.
use crate::{graph, prepare, workers};
use instrumentation::{Instruments, Off};
use ryo_operators::compare::types::ExpressionColumn;
use ryo_operators::compare::types::Function;
use ryo_operators::compare::types::FunctionCall;
use ryo_operators::compare::types::LiteralText;
use ryo_operators::compare::types::PlanConstant;
use ryo_operators::compare::types::PlanExpression;
use ryo_operators::compare::types::SharedExpression;
use ryo_operators::compare::types::SourceAlias;
use ryo_operators::operands::types::CountMark;
use ryo_operators::operands::types::ProbeMark;
use ryo_operators::operands::types::RowCondition;
use ryo_operators::operands::types::SelectSource;
use ryo_operators::operands::types::SelectedColumns;
use ryo_operators::operator_catalog::types::OperatorCall;
use ryo_operators::operator_catalog::types::SelectArguments;
use ryo_operators::prepare::interface::PrepareServicePort;
use ryo_operators::prepare::types::PreparedProgram;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_operators::prepare::types::StepScope;
use ryo_operators::steps::types::PlanNodeId;
use ryo_operators::steps::types::RelationInput;
use ryo_operators::steps::types::StepNumber;
use ryo_plan::expansion::types::{EmitSubject, PlanEmit, PlanRelation, RelationSource, RuleEmit};
use ryo_plan::lower::interface::LowerServicePort;
use ryo_plan::lower::types::{
    BindingNumber, BindingSlice, LogicalInputs, Plan, PlannedRule, WorkerRule,
};
use ryo_plan::partition::types::{RuleCut, RuleSlice};
use ryo_programs::bind::interface::BindServicePort;
use ryo_programs::bind::types::BindLanguage;
use ryo_programs::bind::types::BindRequest;
use ryo_programs::bind::types::BoundPrograms;
use ryo_programs::load::types::Admission;
use ryo_programs::load::types::AdmittedRule;
use ryo_programs::load::types::HostFiles;
use ryo_programs::load::types::HostSlicing;
use ryo_programs::load::types::InventoryNeed;
use ryo_programs::load::types::LayoutUse;
use ryo_programs::load::types::LinkedLanguage;
use ryo_programs::load::types::LoadEntry;
use ryo_programs::load::types::ProgramBase;
use ryo_programs::load::types::Programs;
use ryo_programs::load::types::RelationSupply;
use ryo_programs::load::types::RuleCoverage;
use ryo_programs::load::types::Supply;
use ryo_programs::load::types::{ProgramParts, ProgramSymbolsView};
use ryo_relations::catalog::interface::CatalogServicePort as _;
use ryo_relations::catalog::types::{FactForm, Relation};
use ryo_relations::description::types::{KindVocabulary, KindWord, LanguageName, RelationName};
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::{FrozenDictionary, TextBytes};
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::{CellWord, ColumnName, Count, ShapeColumn};
use std::borrow::Cow;
/// Bind the real planning passes for a fixture.
pub(crate) fn lower_service<I>(kit: I) -> impl LowerServicePort
where
    I: Instruments,
{
    graph::lower_with(
        kit.clone(),
        ryo_plan::lower::concepts::canonical::factory::new(kit.clone()),
        graph::passes(kit.clone()),
        graph::partition(kit),
    )
}
/// Prepare programs against the selected test dictionaries.
pub(crate) fn prepare_service() -> impl PrepareServicePort + Send {
    prepare::preparation(workers::dictionaries(Off), Off)
}
/// Bind programs with worker dictionaries.
pub(crate) fn bind_service<I>(instruments: I) -> impl BindServicePort
where
    I: Instruments + Clone,
{
    bind_with(
        instruments.clone(),
        workers::dictionaries(instruments),
        workers::dictionaries(Off),
    )
}
/// Bind with the scan fixture services.
pub(crate) fn bind_with<I, D, O>(instruments: I, words: D, kernels: O) -> impl BindServicePort
where
    D: InternServicePort<Instruments = I>,
    O: InternServicePort<Instruments = Off>,
    I: Instruments + Clone,
{
    ryo_programs::bind::factory::new(
        lower_service(instruments.clone()),
        ryo_operators::prepare::concepts::logical_program::factory::new(instruments.clone()),
        prepare::preparation(kernels, Off),
        ryo_programs::bind::concepts::classification::factory::new(
            graph::relations(Off),
            words.clone(),
            instruments.clone(),
        ),
        ryo_programs::bind::concepts::binding_merge::factory::new(instruments.clone()),
        words,
        instruments,
    )
}

/// Builds a `Shape` matching every column of catalog `relation`.
pub(crate) fn catalog_shape(relation: Relation) -> Shape {
    let catalog = graph::relations(Off);
    let cols: Vec<ShapeColumn> = catalog
        .columns(relation)
        .iter()
        .map(|&column| ShapeColumn {
            name: ColumnName::from(<&str>::from(catalog.column_name(column)).to_owned()),
            kind: catalog.kind(column),
        })
        .collect();
    Shape::from(cols)
}

/// Builds a `PlanRelation` for catalog `relation` with its exact catalog schema.
pub(crate) fn catalog_plan_relation(relation: Relation) -> PlanRelation {
    let catalog = graph::relations(Off);
    PlanRelation {
        name: RelationName::from(<&str>::from(catalog.name(relation)).to_owned()),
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
    dict: &mut Dictionary,
    kind_names: &[&str],
) -> Cow<'static, [CellWord]> {
    let dictionaries = workers::dictionaries(Off);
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
    prepared: PreparedProgram,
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
    let dict_service = workers::dictionaries(Off);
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
        let logical = lower.logical(&plan, &worker);
        let inputs = LogicalInputs::from(&logical);
        let prepared = prepare
            .prepare(&lower.program(&inputs), &kind_words, &mut dict)
            .unwrap_or_else(|err| panic!("prepare rule {:?} failed: {err}", planned.rule));
        entries.push(make_load_entry(
            planned.rule,
            prepared,
            relations,
            emit_scope,
        ));
    }
    let frozen = dict_service.freeze(dict);
    Programs::from(ProgramParts {
        symbols: frozen,
        absent,
        catalogs: vec![plan],
        rules: entries,
    })
}

/// Builds a `LinkedLanguage` supplying `relations` and `kind_names` for `BindServicePort`.
pub(crate) fn linked_language(
    name: &str,
    kind_names: &[&str],
    relations: &[Relation],
) -> LinkedLanguage {
    let catalog = graph::relations(Off);
    LinkedLanguage {
        vocabulary: KindVocabulary {
            grammar: Vec::new(),
            roots: Vec::new(),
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
                supply: match catalog.fact_form(relation) {
                    FactForm::NodeTable(_) => Supply::Tree,
                    FactForm::Filled { .. } => Supply::Filled,
                },
            })
            .collect(),
        declares: Vec::new(),
    }
}

/// Binds `rules` of `programs` against `language` using the real `BindServicePort`.
pub(crate) fn bind_programs(
    programs: &Programs,
    language: Option<&LinkedLanguage>,
    kind_names: &[&str],
    rules: &[(u32, usize)],
) -> (BoundPrograms, Dictionary) {
    let mut dict = workers::dictionaries(Off).layer(ProgramSymbolsView::from(programs).0);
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
