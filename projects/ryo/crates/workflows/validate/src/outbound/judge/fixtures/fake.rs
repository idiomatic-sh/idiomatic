//! The fake of the `judge` port: what the core's tests stand in for it with.
use super::super::interface::JudgeOutboundPort;
use crate::outbound::check::fixtures::fake;
use crate::outbound::check::fixtures::fake::{CallLog, CallStep, NoopInstruments};
use ryo_operators::operator_catalog::errors::{NoColumnNamedFault, OperatorFault};
use ryo_operators::run::types::StepCount;
use ryo_operators::steps::types::StepNumber;
use ryo_plan::expansion::concepts as ex;
use ryo_plan::expansion::interface::ExpansionParts;
use ryo_plan::lower::concepts as low;
use ryo_plan::lower::concepts::merge::interface::MergePasses;
use ryo_plan::lower::errors::{PlanError, PlanLoweringError, UnknownKind, WrittenText};
use ryo_plan::lower::interface::{LowerServicePort, LowerStages};
use ryo_plan::lower::types::{JudgedQuery, LowerParts};
use ryo_plan::partition::concepts as cut;
use ryo_plan::partition::interface::PartitionServicePort;
use ryo_plan::passes::concepts::{axis_marks, plan_expressions, reachability, select_marks};
use ryo_plan::typing::concepts as ty;
use ryo_plan::typing::interface::TypingServicePort;
use ryo_relations::catalog::interface::CatalogServicePort as _;
use ryo_relations::catalog::types::{NameRef, RelationLookup};
use ryo_relations::description::types::{KindVocabularies, KindWord};
use ryo_ryoql::check::errors::CheckError;
use ryo_ryoql::check::interface::CheckServicePort as _;
use ryo_ryoql::check::types::{CheckedQuery, QueryRequest};
use ryo_ryoql::query_syntax::types::{
    ArgumentValue, Call, Columns, Condition, Expression, SelectColumn, SelectedValue,
    SourceReference, WrittenOperand,
};
use ryo_ryoql::query_tokens::types::{Attribution, QuerySpan, QueryView, RefusalMessage};
use ryo_ryoql::ryo_ql_syntax::schema::RyoQlQuery;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::ColumnName;
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex, PoisonError};

/// Exercise the adapter with a real planner, independent of the validator factory.
pub(crate) fn real_judge()
-> impl Fn(&CheckedQuery, &KindVocabularies) -> Result<JudgedQuery, PlanError> + Send + Sync {
    let lower = real_lower_service();
    move |checked, kinds| lower.judge(checked, kinds)
}

/// Assembles the query typing service for contract lowering proofs.
fn build_typing(kit: NoopInstruments) -> impl TypingServicePort {
    let sessions = ryo_plan::typing_sessions::factory::new(kit, move || {
        let checks = || ty::checks::factory::new(kit);
        let resolve = || ty::resolve::factory::new(checks(), kit);
        let condition_typing = ty::condition_typing::factory::new(checks(), kit);
        let select = ty::select::factory::new(checks(), kit, resolve(), condition_typing);
        let graph = ty::graph::factory::new(checks(), resolve(), kit);
        let grouping = ty::grouping::factory::new(checks(), resolve(), kit);
        let pattern_typing = ty::pattern_typing::factory::new(checks(), resolve(), kit);
        let reshape = ty::reshape::factory::new(checks(), resolve(), kit);
        let ty_calls = ty::calls::factory::new(
            checks(),
            resolve(),
            kit,
            graph,
            grouping,
            pattern_typing,
            reshape,
        );
        ryo_plan::statement_typing::factory::new(resolve(), kit, select, ty_calls, checks())
    });
    let cat = fake::relations(kit);
    ryo_plan::factory::new(
        fake::relations(kit),
        cat.description(),
        cat.terms(),
        sessions,
        kit,
    )
}

/// Assembles the partition analysis service for contract lowering proofs.
fn build_partition(kit: NoopInstruments) -> impl PartitionServicePort {
    let columns = || cut::columns::factory::new(kit);
    let anchors = || cut::anchors::factory::new(columns(), kit);
    let subtree = || cut::subtree::factory::new(columns(), kit);
    let classify = || cut::classify::factory::new(anchors(), columns(), subtree(), kit);
    let locality = || cut::locality::factory::new(anchors(), columns(), kit, subtree(), classify());
    let origin = || cut::origin::factory::new(columns(), kit);
    let partition_demand = cut::partition_demand::factory::new(columns(), kit, origin());
    let filters = cut::filters::factory::new(columns(), kit);
    let crossings =
        cut::crossings::factory::new(anchors(), kit, partition_demand, columns(), filters);
    ryo_plan::partition::factory::new(columns(), kit, locality(), anchors(), crossings)
}

/// Builds a real plan lowering service for adapter contract proofs.
pub(crate) fn real_lower_service() -> impl LowerServicePort {
    let kit = NoopInstruments;
    let catalog = || fake::relations(kit);
    let operators = || fake::operators(kit);

    let items = ryo_operators::scalar_selection::factory::new(kit);
    let patterns = ryo_operators::compare::concepts::glob_pattern::factory::new(kit);
    let globs = ryo_operators::compare::concepts::glob_matching::factory::new(kit, patterns);
    let scalar = ryo_operators::compare::concepts::scalar_evaluation::factory::new(kit, items);
    let compare = ryo_operators::compare::factory::new(
        ryo_operators::compare::concepts::evaluation_binding::factory::new(scalar, globs, kit),
        kit,
    );

    let normalization = ryo_plan::lower::concepts::canonical::factory::new(kit);
    let split = || low::split::factory::new(ex::state::factory::new(kit), kit);
    let merge = low::merge::factory::new(
        ex::state::factory::new(kit),
        MergePasses {
            bases: low::projection_bases::factory::new(catalog(), kit),
            widening: low::cse::factory::new(kit, normalization.clone()),
            interner: low::step_intern::factory::new(kit, normalization.clone()),
            projections: low::unfold::factory::new(kit, normalization.clone()),
            split: split(),
        },
        operators(),
        kit,
        normalization.clone(),
    );

    let arguments = ryo_plan::arguments::factory::new(kit);
    let parsers = ryo_plan::parsers::factory::new(arguments.clone(), kit);
    let text = ryo_plan::text_ops::factory::new(arguments.clone(), parsers.clone(), kit);
    let calls = ryo_plan::operators::factory::new(arguments.clone(), parsers, text, kit);
    let conditions = ex::select_conditions::factory::new(kit);
    let scopes = ex::state::factory::new(kit);
    let fragments = ex::fragment_statements::factory::new(kit, conditions.clone(), scopes.clone());
    let expand = ryo_plan::expansion::factory::new(
        ExpansionParts {
            relations: ex::relations::factory::new(catalog(), kit),
            pack: ex::pack::factory::new(kit, scopes.clone()),
            fragments: fragments.clone(),
            conditions: conditions.clone(),
            joins: ex::join::factory::new(kit, conditions, fragments),
            scopes,
        },
        operators(),
        arguments,
        calls,
        kit,
    );

    let kind_check = ryo_plan::kind_check::factory::new(catalog(), compare, kit);
    let typing = build_typing(kit);

    let expressions = || plan_expressions::factory::new(kit);
    let analysis = || reachability::factory::new(kit, expressions());
    let axes = axis_marks::factory::new(kit, expressions(), analysis());
    let selects = select_marks::factory::new(kit, analysis());
    let passes = ryo_plan::passes::factory::new(kit, expressions(), axes, selects);
    let partition = build_partition(kit);

    let columns = || cut::columns::factory::new(kit);
    let anchors = || cut::anchors::factory::new(columns(), kit);
    let subtree = || cut::subtree::factory::new(columns(), kit);
    let classify = || cut::classify::factory::new(anchors(), columns(), subtree(), kit);
    let locality = cut::locality::factory::new(anchors(), columns(), kit, subtree(), classify());
    let pushdown = cut::pushdown::factory::new(
        ex::state::factory::new(kit),
        columns(),
        cut::origin::factory::new(columns(), kit),
        kit,
        locality,
    );
    let stages = LowerStages {
        cut_filters: pushdown,
        reachability: split(),
        query_packs: low::judge::factory::new(kit),
        interner: low::step_intern::factory::new(kit, normalization),
        programs: ryo_operators::prepare::concepts::logical_program::factory::new(kit),
    };

    let parts = LowerParts {
        merge,
        expand,
        kind_check,
        typing,
        passes,
        partition,
    };
    ryo_plan::lower::factory::new(kit, parts, stages)
}

/// Checks raw RyoQL text through the real front checker for judge contract fixtures.
pub(crate) fn checked_query_from(source: &str) -> CheckedQuery {
    let text = RyoQlQuery::try_from(QueryView::from(source)).expect("contract query parses");
    fake::real_check_service()
        .check(QueryRequest {
            text,
            hosted: Vec::new(),
            observations: Vec::new(),
            named: Vec::new(),
        })
        .expect("contract query passes check")
}

/// Builds a checked query referencing `kind = "function_item"` for judge contract proofs.
pub(crate) fn sample_checked_query() -> CheckedQuery {
    checked_query_from(
        "let nodes = select id, kind from \"syntax-tree\" where kind = \"function_item\";\nemit nodes subject id key(id);",
    )
}

/// Captured invocation handed to [`JudgeFake::judge`].
pub(crate) struct ObservedJudge {
    /// The checked query passed to `judge`.
    checked: CheckedQuery,
    /// The kind vocabularies passed to `judge`.
    kinds: KindVocabularies,
}

impl ObservedJudge {
    /// Borrows the captured checked query.
    pub(crate) const fn checked(&self) -> &CheckedQuery {
        &self.checked
    }

    /// Borrows the captured kind vocabularies.
    pub(crate) const fn kinds(&self) -> &KindVocabularies {
        &self.kinds
    }
}

/// Scripted fake together with a handle for inspecting observed `judge` calls.
pub(crate) struct ScriptedJudge {
    /// The `JudgeOutboundPort` fake instance.
    fake: JudgeFake,
    /// Recorded `judge` invocations in call order.
    observed: Arc<Mutex<Vec<ObservedJudge>>>,
}

impl ScriptedJudge {
    /// Extracts the `JudgeFake` instance.
    pub(crate) fn into_fake(self) -> JudgeFake {
        self.fake
    }

    /// Clones the handle for reading observed `judge` calls.
    pub(crate) fn observed(&self) -> Arc<Mutex<Vec<ObservedJudge>>> {
        Arc::clone(&self.observed)
    }
}

/// Looks up the column names exposed by a built-in catalog, hosted, or named relation.
fn relation_columns(relation: &str, checked: &CheckedQuery) -> Option<Vec<String>> {
    let catalog = fake::relations(NoopInstruments);
    if let RelationLookup::Found(rel) = catalog.relation_named(NameRef::from(relation)) {
        return Some(
            catalog
                .columns(rel)
                .iter()
                .map(|&col| <&str>::from(catalog.column_name(col)).to_owned())
                .collect(),
        );
    }
    if let Some(named) = checked
        .named
        .iter()
        .find(|schema| schema.name.as_ref() == relation)
    {
        return Some(
            named
                .columns
                .iter()
                .map(|col| col.name.as_ref().to_owned())
                .collect(),
        );
    }
    checked
        .hosted
        .iter()
        .find(|hosted| hosted.name.as_ref() == relation)
        .map(|hosted| {
            hosted
                .columns
                .iter()
                .map(|col| col.name.as_ref().to_owned())
                .collect()
        })
}

/// Collects literal `kind = "<word>"` comparisons from a condition list.
fn collect_kind_words(conditions: &[Condition], out: &mut Vec<String>) {
    for condition in conditions {
        match condition {
            Condition::Test(filter) => {
                if let (WrittenOperand::Column(col), WrittenOperand::Text(lit)) =
                    (&filter.left, &filter.right)
                    && col.column.as_ref() == "kind"
                {
                    out.push(lit.as_ref().to_owned());
                }
            }
            Condition::Any(groups) => {
                for group in groups {
                    collect_kind_words(group, out);
                }
            }
            Condition::Not(inner) => collect_kind_words(inner, out),
        }
    }
}

/// Type-checks selected columns in `checked.linked.steps` against catalog/hosted/named schemas.
fn check_typed_steps(checked: &CheckedQuery) -> Result<HashMap<String, Vec<String>>, PlanError> {
    let mut typed_cols: HashMap<String, Vec<String>> = HashMap::new();
    for step in &checked.linked.steps {
        let step_name = step.name.0.as_ref().to_owned();
        let Expression::Select(select) = &step.expression else {
            continue;
        };
        let SourceReference::Relation(rel) = &select.from.reference else {
            continue;
        };
        let Some(available) = relation_columns(rel.as_ref(), checked) else {
            continue;
        };
        let kept = match &select.columns {
            Columns::Every => available,
            Columns::Listed(listed) => check_selected_columns(listed, &available, step.span)?,
        };
        drop(typed_cols.insert(step_name, kept));
    }
    Ok(typed_cols)
}

/// Validates listed select columns against `available` and returns the kept column names.
fn check_selected_columns(
    listed: &[SelectColumn],
    available: &[String],
    span: QuerySpan,
) -> Result<Vec<String>, PlanError> {
    let mut kept = Vec::new();
    for item in listed {
        let SelectedValue::Column(col_ref) = &item.column else {
            continue;
        };
        let name = col_ref.column.as_ref();
        if !available.iter().any(|candidate| candidate == name) {
            return Err(PlanError::Refused(CheckError::Invalid {
                span,
                message: RefusalMessage::from(format!("unknown column `{name}`")),
            }));
        }
        kept.push(name.to_owned());
    }
    Ok(kept)
}

/// Checks `project` call arguments against `input_cols`, reporting admission failures.
fn check_project_columns(
    call: &Call,
    index: usize,
    input_cols: &[String],
) -> Result<Vec<String>, PlanError> {
    let Some(ArgumentValue::List(requested)) = call
        .arguments
        .iter()
        .find_map(|arg| (arg.name.as_ref() == "columns").then_some(&arg.value))
    else {
        return Ok(Vec::new());
    };
    let mut projected = Vec::new();
    for entry in requested {
        let ArgumentValue::Text(lit) = entry else {
            continue;
        };
        let col_name = lit.as_ref();
        if !input_cols.iter().any(|candidate| candidate == col_name) {
            return Err(PlanError::Admission {
                step: StepNumber::from(index),
                origin: Attribution::Unlocated,
                span: call.span,
                fault: OperatorFault::NoColumnNamed(Box::new(NoColumnNamedFault {
                    name: ColumnName::from(col_name.to_owned()),
                    shape: Shape::from(Vec::new()),
                })),
            });
        }
        projected.push(col_name.to_owned());
    }
    Ok(projected)
}

/// Validates root `project` operator admission across `checked.root.steps`.
fn check_root_admission(checked: &CheckedQuery) -> Result<(), PlanError> {
    let mut root_cols: HashMap<String, Vec<String>> = HashMap::new();
    for (index, step) in checked.root.steps.iter().enumerate() {
        let step_name = step.name.0.as_ref().to_owned();
        match &step.expression {
            Expression::Select(select) => {
                let SourceReference::Relation(rel) = &select.from.reference else {
                    continue;
                };
                let Some(available) = relation_columns(rel.as_ref(), checked) else {
                    continue;
                };
                let kept = match &select.columns {
                    Columns::Every => available,
                    Columns::Listed(listed) => listed
                        .iter()
                        .filter_map(|item| match &item.column {
                            SelectedValue::Column(col_ref) => {
                                Some(col_ref.column.as_ref().to_owned())
                            }
                            SelectedValue::Applied(_) | SelectedValue::Constant(_) => None,
                        })
                        .collect(),
                };
                drop(root_cols.insert(step_name, kept));
            }
            Expression::Call(call) => {
                if call.name.as_ref() != "project" {
                    continue;
                }
                let from_step = call
                    .arguments
                    .iter()
                    .find_map(|arg| (arg.name.as_ref() == "from").then_some(&arg.value));
                let input_cols = match from_step {
                    Some(ArgumentValue::Step(name)) => root_cols.get(name.0.as_ref()),
                    Some(ArgumentValue::Word(word)) => root_cols.get(word.as_ref()),
                    _ => None,
                };
                if let Some(cols) = input_cols {
                    let projected = check_project_columns(call, index, cols)?;
                    drop(root_cols.insert(step_name, projected));
                }
            }
        }
    }
    Ok(())
}

/// Validates `kind = "<word>"` comparisons against `kinds` when vocabularies are non-empty.
fn check_kinds(checked: &CheckedQuery, kinds: &KindVocabularies) -> Result<(), PlanError> {
    if !checked.observations.is_empty() || kinds.0.is_empty() {
        return Ok(());
    }
    let mut kind_words = Vec::new();
    for step in &checked.linked.steps {
        if let Expression::Select(select) = &step.expression {
            collect_kind_words(&select.filters, &mut kind_words);
        }
    }
    for word in kind_words {
        let known = kinds.0.iter().any(|vocab| {
            vocab
                .kinds
                .iter()
                .any(|declared| declared.as_ref() == word.as_str())
        });
        if !known {
            return Err(PlanError::UnknownKind(UnknownKind {
                word: KindWord::from(word),
                languages: kinds.0.iter().map(|vocab| vocab.language.clone()).collect(),
            }));
        }
    }
    Ok(())
}

/// Evaluates `checked` against `kinds` purely in memory without invoking `LowerService`.
fn judge_in_memory(
    checked: &CheckedQuery,
    kinds: &KindVocabularies,
) -> Result<JudgedQuery, PlanError> {
    let typed_cols = check_typed_steps(checked)?;
    check_root_admission(checked)?;

    let emit_step = checked.root.emit.step.0.as_ref();
    if emit_step.is_empty() {
        return Err(PlanError::MissingEmit);
    }
    if !checked.root.steps.is_empty()
        && !checked
            .root
            .steps
            .iter()
            .any(|step| step.name.0.as_ref() == emit_step)
    {
        return Err(PlanError::Unplanned(PlanLoweringError::UnknownStep(
            WrittenText::from(emit_step.to_owned()),
        )));
    }

    check_kinds(checked, kinds)?;

    let steps = u64::try_from(checked.linked.steps.len().max(1)).unwrap_or(1_u64);
    let headings = typed_cols
        .get(emit_step)
        .map(|cols| {
            cols.iter()
                .map(|name| ColumnName::from(name.clone()))
                .collect()
        })
        .unwrap_or_default();
    Ok(JudgedQuery {
        steps: StepCount::from(steps),
        headings,
    })
}

/// Behaviour mode of [`JudgeFake`].
enum Mode {
    /// Genuine in-memory fake verifying typing, admission, emit, and kind checks without `LowerService`.
    InMemory {
        /// Optional shared cross-port call log.
        log: Option<CallLog>,
        /// Captured invocations handed to `judge`.
        observed: Arc<Mutex<Vec<ObservedJudge>>>,
    },
    /// Replays scripted responses and records observed inputs.
    Scripted {
        /// Shared cross-port call log.
        log: Option<CallLog>,
        /// FIFO judge results.
        answers: Mutex<VecDeque<Result<JudgedQuery, PlanError>>>,
        /// Captured invocations handed to `judge`.
        observed: Arc<Mutex<Vec<ObservedJudge>>>,
    },
}

/// What the core's tests stand in for `judge` with.
pub(crate) struct JudgeFake {
    /// Selected execution mode.
    mode: Mode,
}

impl JudgeFake {
    /// Builds a genuine in-memory fake satisfying the `JudgeOutboundPort` contract without `LowerService`.
    pub(crate) fn in_memory() -> Self {
        Self::in_memory_with_log(None).into_fake()
    }

    /// Builds a genuine in-memory fake with an optional call log and observation handle.
    pub(crate) fn in_memory_with_log(log: Option<CallLog>) -> ScriptedJudge {
        let observed = Arc::new(Mutex::new(Vec::new()));
        let fake = Self {
            mode: Mode::InMemory {
                log,
                observed: Arc::clone(&observed),
            },
        };
        ScriptedJudge { fake, observed }
    }

    /// Builds a scripted fake for use-case tests.
    pub(crate) fn scripted(
        log: Option<CallLog>,
        answers: Vec<Result<JudgedQuery, PlanError>>,
    ) -> ScriptedJudge {
        let observed = Arc::new(Mutex::new(Vec::new()));
        let fake = Self {
            mode: Mode::Scripted {
                log,
                answers: Mutex::new(answers.into()),
                observed: Arc::clone(&observed),
            },
        };
        ScriptedJudge { fake, observed }
    }
}

impl JudgeOutboundPort for JudgeFake {
    fn judge(
        &self,
        checked: &CheckedQuery,
        kinds: &KindVocabularies,
    ) -> Result<JudgedQuery, PlanError> {
        match &self.mode {
            Mode::InMemory { log, observed } => {
                if let Some(entries) = log {
                    entries.push(CallStep::Judge);
                }
                observed
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .push(ObservedJudge {
                        checked: checked.clone(),
                        kinds: kinds.clone(),
                    });
                judge_in_memory(checked, kinds)
            }
            Mode::Scripted {
                log,
                answers,
                observed,
            } => {
                if let Some(entries) = log {
                    entries.push(CallStep::Judge);
                }
                observed
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .push(ObservedJudge {
                        checked: checked.clone(),
                        kinds: kinds.clone(),
                    });
                answers
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .pop_front()
                    .expect("JudgeFake scripted judge answers exhausted")
            }
        }
    }
}

#[cfg(test)]
#[path = "fake_test.rs"]
mod tests;
