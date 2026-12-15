//! The fake of the `judge` port: what the core's tests stand in for it with.

use super::super::interface::JudgeOutboundPort;
use crate::outbound::check::fixtures::fake::{
    CallLog, CallStep, NoopInstruments, real_check_service,
};
use ryo_operators::{CompareService, OperatorCatalogService, OperatorFault, StepCount, StepNumber};
use ryo_plan::lower::service::LowerEnv;
use ryo_plan::partition::service::PartitionService;
use ryo_plan::passes::service::PassesService;
use ryo_plan::{ArgumentsService, OperatorsService, ParsersService, TextOpsService};
use ryo_plan::{
    LowerParts, LowerService,
    lower::errors::PlanError,
    lower::types::{JudgedQuery, PlanLoweringError, UnknownKind, WrittenText},
};
use ryo_relations::{
    CatalogService, DescriptionService, TermsService,
    catalog::interface::Catalog as _,
    catalog::types::{NameRef, RelationLookup},
    description::types::{KindVocabularies, KindWord},
};
use ryo_ryoql::ryo_ql_syntax::service::{
    argument_name_text, operation_name_text, step_spelling_text, written_literal_text,
    written_relation_text,
};
use ryo_ryoql::{
    ArgumentValue, Attribution, Check as _, CheckError, CheckedQuery, Columns, Condition,
    Expression, QueryRequest, QueryView, RefusalMessage, RyoQlQuery, SelectedValue,
    SourceReference, WrittenOperand,
};
use ryo_table::table::{schema::Shape, types::ColumnName};
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex, PoisonError};

/// Lowering environment used by [`real_lower_service`].
pub(crate) struct ContractLowerEnv {
    /// Source of relation descriptions.
    catalog: CatalogService,
    /// Operators available for logical merging.
    operators: OperatorCatalogService<NoopInstruments>,
    /// Recorder for merge and normalization.
    instruments: NoopInstruments,
}

impl LowerEnv for ContractLowerEnv {
    type Expand = ryo_plan::ExpansionService<
        CatalogService,
        OperatorCatalogService<NoopInstruments>,
        ArgumentsService<NoopInstruments>,
        OperatorsService<
            ArgumentsService<NoopInstruments>,
            ParsersService<ArgumentsService<NoopInstruments>, NoopInstruments>,
            TextOpsService<
                ArgumentsService<NoopInstruments>,
                ParsersService<ArgumentsService<NoopInstruments>, NoopInstruments>,
                NoopInstruments,
            >,
            NoopInstruments,
        >,
        NoopInstruments,
    >;
    type KindCheck = ryo_plan::KindCheckService<
        CatalogService,
        CompareService<NoopInstruments>,
        NoopInstruments,
    >;
    type Typing = ryo_plan::TypingService<
        CatalogService,
        DescriptionService,
        TermsService,
        ryo_plan::factory::QuerySessions<NoopInstruments>,
    >;
    type Passes = PassesService<NoopInstruments>;
    type Partition = PartitionService<NoopInstruments>;
    type Instruments = NoopInstruments;
}

impl ryo_plan::lower::interface::MergeSessionsServicePort for ContractLowerEnv {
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

/// Builds a real plan lowering service for adapter contract proofs.
pub(crate) fn real_lower_service() -> LowerService<ContractLowerEnv> {
    ryo_plan::factory::new(LowerParts {
        sessions: ContractLowerEnv {
            catalog: CatalogService,
            operators: OperatorCatalogService::new(
                ryo_operators::OperatorItems::all(),
                NoopInstruments,
            ),
            instruments: NoopInstruments,
        },
        expand: {
            let arguments = ArgumentsService::new(NoopInstruments);
            let parsers = ParsersService::new(arguments.clone(), NoopInstruments);
            let text = TextOpsService::new(arguments.clone(), parsers.clone(), NoopInstruments);
            let calls = OperatorsService::new(arguments.clone(), parsers, text, NoopInstruments);
            ryo_plan::ExpansionService::new(
                CatalogService,
                OperatorCatalogService::new(ryo_operators::OperatorItems::all(), NoopInstruments),
                arguments,
                calls,
                NoopInstruments,
            )
        },
        kind_check: ryo_plan::KindCheckService::new(
            CatalogService,
            CompareService::new(ryo_operators::FunctionItems::all(), NoopInstruments),
            NoopInstruments,
        ),
        typing: ryo_plan::factory::new((
            CatalogService,
            DescriptionService,
            TermsService,
            ryo_plan::factory::QuerySessions(NoopInstruments),
        ))
        .typing(),
        passes: PassesService::new(NoopInstruments),
        partition: PartitionService::new(NoopInstruments),
        instruments: NoopInstruments,
    })
    .lower()
}

/// Checks raw RyoQL text through the real front checker for judge contract fixtures.
pub(crate) fn checked_query_from(source: &str) -> CheckedQuery {
    let text = RyoQlQuery::try_from(QueryView::from(source)).expect("contract query parses");
    real_check_service()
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
    if let RelationLookup::Found(rel) = CatalogService.relation_named(NameRef::from(relation)) {
        return Some(
            CatalogService
                .columns(rel)
                .iter()
                .map(|&col| <&str>::from(CatalogService.column_name(col)).to_owned())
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
                    out.push(<&str>::from(written_literal_text(lit)).to_owned());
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
        let step_name = <&str>::from(step_spelling_text(&step.name.0)).to_owned();
        let Expression::Select(select) = &step.expression else {
            continue;
        };
        let SourceReference::Relation(rel) = &select.from.reference else {
            continue;
        };
        let Some(available) = relation_columns(<&str>::from(written_relation_text(rel)), checked)
        else {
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
    listed: &[ryo_ryoql::SelectColumn],
    available: &[String],
    span: ryo_ryoql::QuerySpan,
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
    call: &ryo_ryoql::Call,
    index: usize,
    input_cols: &[String],
) -> Result<Vec<String>, PlanError> {
    let Some(ArgumentValue::List(requested)) = call.arguments.iter().find_map(|arg| {
        (<&str>::from(argument_name_text(&arg.name)) == "columns").then_some(&arg.value)
    }) else {
        return Ok(Vec::new());
    };
    let mut projected = Vec::new();
    for entry in requested {
        let ArgumentValue::Text(lit) = entry else {
            continue;
        };
        let col_name = <&str>::from(written_literal_text(lit));
        if !input_cols.iter().any(|candidate| candidate == col_name) {
            return Err(PlanError::Admission {
                step: StepNumber::from(index),
                origin: Attribution::Unlocated,
                span: call.span,
                fault: OperatorFault::NoColumnNamed(Box::new(ryo_operators::NoColumnNamedFault {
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
        let step_name = <&str>::from(step_spelling_text(&step.name.0)).to_owned();
        match &step.expression {
            Expression::Select(select) => {
                let SourceReference::Relation(rel) = &select.from.reference else {
                    continue;
                };
                let Some(available) =
                    relation_columns(<&str>::from(written_relation_text(rel)), checked)
                else {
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
                if <&str>::from(operation_name_text(&call.name)) != "project" {
                    continue;
                }
                let from_step = call.arguments.iter().find_map(|arg| {
                    (<&str>::from(argument_name_text(&arg.name)) == "from").then_some(&arg.value)
                });
                let input_cols = match from_step {
                    Some(ArgumentValue::Step(name)) => {
                        root_cols.get(<&str>::from(step_spelling_text(&name.0)))
                    }
                    Some(ArgumentValue::Word(word)) => root_cols.get(<&str>::from(
                        ryo_ryoql::ryo_ql_syntax::service::word_text_text(word),
                    )),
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

    let emit_step = <&str>::from(step_spelling_text(&checked.root.emit.step.0));
    if emit_step.is_empty() {
        return Err(PlanError::MissingEmit);
    }
    if !checked.root.steps.is_empty()
        && !checked
            .root
            .steps
            .iter()
            .any(|step| <&str>::from(step_spelling_text(&step.name.0)) == emit_step)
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
