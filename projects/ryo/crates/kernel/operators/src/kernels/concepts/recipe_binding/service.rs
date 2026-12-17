//! Operator catalog identity lookup, item binding, regex compilation.
use super::interface::RecipeBindingServicePort;
use super::schema::ByteMatcher;
use crate::compare::concepts::binding::interface::BindingServicePort;
use crate::compare::concepts::binding::schema::{BoundColumns, SelectBindStep, SelectBinder};
use crate::compare::concepts::binding_words::interface::BindingWordsServicePort;
use crate::compare::concepts::evaluation_binding::interface::{
    EvaluationBindingServicePort, EvaluatorConstructorServicePort,
};
use crate::compare::concepts::scalar_words::interface::ScalarWordsServicePort;
use crate::compare::interface::CompareServicePort;
use crate::compare::schema::WorkerFork;
use crate::compare::schema::{GlobPatternList, PatternBytes};
use crate::compare::types::{BoundComparison, BoundPredicate, Function, LiteralText, Scalar};
use crate::kernel_prepare::interface::OperatorShapeServicePort;
use crate::kernel_prepare::types::PreparedStep;
use crate::kernels::concepts::recipe::interface::RecipeServicePort;
use crate::kernels::concepts::recipe::types::{BoundOperation, RecipeScope, StepRecipe};
use crate::kernels::concepts::select_uniqueness::{
    interface::SelectUniquenessServicePort, schema::BoundProjectionFacts, types::RowDelivery,
};
use crate::kernels::concepts::selection_access::{
    interface::SelectionAccessServicePort,
    types::{AccessPath, PredicateAdmission},
};
use crate::kernels::concepts::selection_compiler::interface::SelectionCompilerServicePort;
use crate::kernels::types::KernelRun;
use crate::kernels::types::SelectionPolicies;
use crate::operator_catalog::collections::operators::select::types::{
    Candidates, Multiplicity, Selection,
};
use crate::operator_catalog::concepts::operator_bindings::interface::OperatorBindingsServicePort;
use crate::operator_catalog::concepts::operator_bindings::types::SelectedRecipe;
use crate::operator_catalog::concepts::operator_selection::interface::OperatorSelectionServicePort;
use crate::operator_catalog::concepts::select_execution::interface::SelectExecutionServicePort;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::{OperatorCall as Call, OperatorName};
use crate::prepare::types::PreparedNode;
use crate::prepare::types::PreparedProgram;
use crate::run::types::OperatorsPoint;
use crate::scalar_bindings::interface::ScalarBindingsServicePort;
use crate::steps::schema::NodeAddress;
use crate::steps::types::PlanNodeId;
use instrumentation::{Instruments, MeasurementCount};
use regex::bytes::Regex;
use rustc_hash::FxHashSet;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use std::fmt::{Debug, Formatter, Result as FmtResult};

use ryo_symbols::intern::types::Dictionary;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::CellWord;
use std::sync::PoisonError;

/// Collect all distinct column references across `shapes` for `SelectedColumns::All`.
fn all_selected_columns(shapes: &[&Shape]) -> Result<Vec<Scalar>, OperatorFault> {
    let mut names = FxHashSet::default();
    let mut fields = Vec::new();
    for (source, shape) in shapes.iter().enumerate() {
        for (idx, col) in shape.as_ref().iter().enumerate() {
            if names.insert(&col.name) {
                let ordinal = u32::try_from(idx).map_err(|_err| OperatorFault::ShapeMismatch)?;
                fields.push(Scalar::Column(source.into(), ordinal.into(), col.kind));
            }
        }
    }
    Ok(fields)
}

/// Package a bound operation into a `PreparedStep` with graph or worker scope.
impl From<(OperatorName, BoundOperation)> for PreparedStep {
    fn from((name, data): (OperatorName, BoundOperation)) -> Self {
        let worker_scoped = matches!(&data, BoundOperation::Pattern(Ok(_)))
            || matches!(&data, BoundOperation::Select(sel) if Option::<&BoundComparison>::from(sel).is_some());
        Self(StepRecipe {
            name,
            scope: if worker_scoped {
                RecipeScope::Worker
            } else {
                RecipeScope::Graph
            },
            data,
        })
    }
}

/// Fork a cached worker-scoped step binding if `node` already carries one in `program`.
fn fork_worker_binding(
    program: &PreparedProgram,
    node: PlanNodeId,
) -> Result<Option<BoundOperation>, OperatorFault> {
    let Some(bound) = program.as_ref().nodes.get(NodeAddress::from(node).0) else {
        return Err(OperatorFault::NotRun);
    };
    let existing = bound
        .binding
        .as_ref()
        .filter(|step| step.as_ref().as_ref().scope == RecipeScope::Worker)
        .map(|step| &step.as_ref().as_ref().data);
    Ok(match existing {
        Some(BoundOperation::Select(selection)) => {
            Some(BoundOperation::Select(WorkerFork(selection).into()))
        }
        Some(BoundOperation::Pattern(pattern)) => Some(BoundOperation::Pattern(pattern.clone())),
        None
        | Some(
            BoundOperation::Read
            | BoundOperation::Columns(_)
            | BoundOperation::Rows(_)
            | BoundOperation::Ranks(_),
        ) => None,
    })
}

/// Look up or compile a byte regex inside the per-prepare pattern cache when present.
fn compile_cached(
    program: &PreparedProgram,
    pattern: &LiteralText,
) -> Result<Regex, OperatorFault> {
    let Some(cache) = &program.as_ref().compile_cache else {
        return ByteMatcher::try_from(pattern).map(Regex::from);
    };
    let bytes = pattern.as_ref().as_bytes();
    let mut guard = cache.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(cached) = guard.raw_regexes.get(bytes) {
        return cached.clone();
    }
    let compiled = ByteMatcher::try_from(pattern).map(Regex::from);
    let _prior = guard
        .raw_regexes
        .insert(PatternBytes(Box::from(bytes)), compiled.clone());
    compiled
}

/// Look up a cached single-pattern scalar predicate inside `program`'s per-prepare cache.
fn lookup_cached_literal(
    program: &PreparedProgram,
    function: Function,
    pattern: &LiteralText,
) -> Option<Result<BoundComparison, OperatorFault>> {
    let cache = program.as_ref().compile_cache.as_ref()?;
    let bytes = pattern.as_ref().as_bytes();
    let guard = cache.lock().unwrap_or_else(PoisonError::into_inner);
    match function {
        Function::Matches => guard.matches.get(bytes).map(|entry| {
            entry
                .clone()
                .map(BoundPredicate::Regex)
                .map(BoundComparison::from)
        }),
        Function::GlobAny => guard
            .single_globs
            .get(bytes)
            .map(|globs| Ok(BoundComparison::from(BoundPredicate::Globs(globs.clone())))),
        Function::Camel
        | Function::Concat
        | Function::EndsWith
        | Function::FloatTextGreaterOrEqual
        | Function::IntegerSuccessor
        | Function::Kebab
        | Function::Lower
        | Function::NaturalLess
        | Function::NumericGreaterOrEqual
        | Function::Pascal
        | Function::Snake
        | Function::StartsWith => None,
    }
}

/// Store a compiled single-pattern scalar predicate inside `program`'s per-prepare cache.
fn store_cached_literal(
    program: &PreparedProgram,
    function: Function,
    pattern: &LiteralText,
    compiled: &Result<BoundComparison, OperatorFault>,
) {
    let Some(cache) = program.as_ref().compile_cache.as_ref() else {
        return;
    };
    let bytes = pattern.as_ref().as_bytes();
    match function {
        Function::Matches => {
            let stored = match compiled {
                Ok(bound) => match bound.as_ref() {
                    BoundPredicate::Regex(re) => Some(Ok(re.clone())),
                    BoundPredicate::Prefix(_)
                    | BoundPredicate::Suffix(_)
                    | BoundPredicate::Globs(_)
                    | BoundPredicate::Natural(_)
                    | BoundPredicate::Numeric(_)
                    | BoundPredicate::Finite(_)
                    | BoundPredicate::Successor(_) => None,
                },
                Err(fault) => Some(Err(fault.clone())),
            };
            if let Some(entry) = stored {
                let mut guard = cache.lock().unwrap_or_else(PoisonError::into_inner);
                let _prior = guard.matches.insert(PatternBytes(Box::from(bytes)), entry);
            }
        }
        Function::GlobAny => {
            if let Ok(bound) = compiled
                && let BoundPredicate::Globs(globs) = bound.as_ref()
            {
                let mut guard = cache.lock().unwrap_or_else(PoisonError::into_inner);
                let _prior = guard
                    .single_globs
                    .insert(PatternBytes(Box::from(bytes)), globs.clone());
            }
        }
        Function::Camel
        | Function::Concat
        | Function::EndsWith
        | Function::FloatTextGreaterOrEqual
        | Function::IntegerSuccessor
        | Function::Kebab
        | Function::Lower
        | Function::NaturalLess
        | Function::NumericGreaterOrEqual
        | Function::Pascal
        | Function::Snake
        | Function::StartsWith => {}
    }
}

/// Look up a cached multi-pattern glob set inside `program`'s per-prepare cache.
fn lookup_cached_globs(
    program: &PreparedProgram,
    patterns: &[LiteralText],
) -> Option<BoundComparison> {
    let cache = program.as_ref().compile_cache.as_ref()?;
    let guard = cache.lock().unwrap_or_else(PoisonError::into_inner);
    guard
        .multi_globs
        .get(patterns)
        .map(|globs| BoundComparison::from(BoundPredicate::Globs(globs.clone())))
}

/// Store a compiled multi-pattern glob set inside `program`'s per-prepare cache.
fn store_cached_globs(
    program: &PreparedProgram,
    patterns: &[LiteralText],
    compiled: &Result<BoundComparison, OperatorFault>,
) {
    let Some(cache) = program.as_ref().compile_cache.as_ref() else {
        return;
    };
    if let Ok(bound) = compiled
        && let BoundPredicate::Globs(globs) = bound.as_ref()
    {
        let mut guard = cache.lock().unwrap_or_else(PoisonError::into_inner);
        let _prior = guard
            .multi_globs
            .insert(GlobPatternList(Box::from(patterns)), globs.clone());
    }
}

/// Compile immutable recipes using the same catalog and expression policy as execution.
#[derive(Clone)]
pub(super) struct RecipeBindingService<C, I, Binder, Select, Uniqueness, Ops> {
    /// Select an access path and resolve candidate columns.
    select: Select,
    /// Select duplicate handling from projection facts.
    uniqueness: Uniqueness,
    /// Resolve predicates and provide the row evaluator.
    compare: C,
    /// Bind literals using the selected vocabulary.
    binder: Binder,
    /// Catalog selected before the worker starts.
    operators: Ops,
    /// Record each binding, including failed attempts.
    kit: I,
}

impl<C, I: Instruments, Binder, Select, Uniqueness, Ops: Clone>
    RecipeBindingService<C, I, Binder, Select, Uniqueness, Ops>
{
    /// Keep the caller's dependencies for the lifetime of the binder.
    pub(super) fn new(
        catalog: &impl OperatorSelectionServicePort<Items = Ops>,
        compare: C,
        binder: Binder,
        kit: I,
        select: Select,
        uniqueness: Uniqueness,
    ) -> Self {
        Self {
            select,
            uniqueness,
            compare,
            binder,
            operators: catalog.selected_operators().clone(),
            kit,
        }
    }
}

impl<C, I, Binder, Select, Uniqueness, Ops> OperatorShapeServicePort<Call>
    for RecipeBindingService<C, I, Binder, Select, Uniqueness, Ops>
where
    Ops: OperatorBindingsServicePort,
{
    fn shape_of(&self, call: &Call, inputs: &[&Shape]) -> Result<Shape, OperatorFault> {
        self.operators.shape_of(call, inputs)
    }
}
impl<C, I, Binder, Select, Uniqueness, Ops> RecipeServicePort<Call>
    for RecipeBindingService<C, I, Binder, Select, Uniqueness, Ops>
where
    Binder: BindingServicePort,
    Ops: OperatorBindingsServicePort,
{
    fn bind_item(
        &self,
        call: &Call,
        inputs: &[&Shape],
        symbols: &mut Dictionary,
    ) -> Result<PreparedStep, OperatorFault> {
        self.bind_selected(self.operators.bind_item(call, inputs)?, symbols)
    }

    fn bind_selected(
        &self,
        selection: SelectedRecipe,
        symbols: &mut Dictionary,
    ) -> Result<PreparedStep, OperatorFault> {
        match selection {
            SelectedRecipe::Ready(step) => Ok(step),
            SelectedRecipe::Rows(shared) => {
                let arguments = shared.as_ref();
                let mut rows = Vec::with_capacity(arguments.rows.len());
                for row in &arguments.rows {
                    if row.cells.len() != arguments.columns.len() {
                        return Err(OperatorFault::LiteralRowWidth);
                    }
                    rows.push(
                        row.cells
                            .iter()
                            .map(|text| {
                                self.binder
                                    .literals()
                                    .intern(symbols, text.as_ref().as_bytes().into())
                            })
                            .collect(),
                    );
                }

                Ok(PreparedStep::from((
                    OperatorName::Rows,
                    BoundOperation::Rows(rows.into()),
                )))
            }
        }
    }
}
impl<C, I, Binder, Select, Uniqueness, Ops> BindingWordsServicePort
    for RecipeBindingService<C, I, Binder, Select, Uniqueness, Ops>
where
    Binder: BindingServicePort,
{
    type Words = Binder::Words;
    fn literals(&self) -> &Self::Words {
        self.binder.literals()
    }
}
impl<C: ScalarBindingsServicePort, I, Binder, Select, Uniqueness, Ops> ScalarBindingsServicePort
    for RecipeBindingService<C, I, Binder, Select, Uniqueness, Ops>
{
    type Selection = C::Selection;
    fn selected_functions(&self) -> &Self::Selection {
        self.compare.selected_functions()
    }
}
impl<C: EvaluationBindingServicePort, I, Binder, Select, Uniqueness, Ops>
    EvaluationBindingServicePort for RecipeBindingService<C, I, Binder, Select, Uniqueness, Ops>
{
    fn evaluation<'a, W>(&'a self) -> impl EvaluatorConstructorServicePort<'a, W>
    where
        W: ScalarWordsServicePort + 'a,
    {
        self.compare.evaluation()
    }
}
impl<
    C,
    I,
    Binder,
    Planner: SelectExecutionServicePort,
    Select: SelectionAccessServicePort,
    Uniqueness: SelectUniquenessServicePort,
    Ops,
> SelectionCompilerServicePort
    for RecipeBindingService<C, I, Binder, SelectionPolicies<Planner, Select>, Uniqueness, Ops>
{
    fn build_selection(
        &self,
        program: &PreparedProgram,
        node: PlanNodeId,
        shapes: &[&Shape],
        condition: Scalar,
        values: Vec<Scalar>,
        admission: Option<Box<OperatorFault>>,
    ) -> Selection {
        let projection = BoundProjectionFacts {
            program,
            node,
            shapes,
            condition: &condition,
            values: &values,
        };
        let multiplicity = match self.uniqueness.select_multiplicity(projection.into()) {
            RowDelivery::All => Multiplicity::All,
            RowDelivery::Distinct => Multiplicity::Distinct,
        };
        let SelectionPolicies { planner, access } = &self.select;
        let candidates = planner.plan_candidates(&condition, shapes.len().into());
        let state = if admission.is_some() {
            PredicateAdmission::Deferred
        } else {
            PredicateAdmission::Admitted
        };
        let candidates = match access.build_selection((&candidates).into(), state) {
            AccessPath::Scan => Candidates::All,
            AccessPath::Probe => candidates,
        };
        Selection {
            admission,
            candidates,
            values,
            condition,
            multiplicity,
        }
    }
}

impl<C, I, Binder, Planner, Select, Uniqueness, Ops> RecipeBindingServicePort
    for RecipeBindingService<C, I, Binder, SelectionPolicies<Planner, Select>, Uniqueness, Ops>
where
    C: CompareServicePort
        + EvaluationBindingServicePort
        + ScalarBindingsServicePort
        + Clone
        + Send
        + Sync,
    I: Instruments,
    Binder: BindingServicePort,
    Planner: SelectExecutionServicePort,
    Select: SelectionAccessServicePort,
    Uniqueness: SelectUniquenessServicePort,
    Ops: OperatorBindingsServicePort + Clone + Send + Sync,
{
    fn bind(
        &self,
        program: &PreparedProgram,
        node: PlanNodeId,
        inputs: &[&Shape],
        kind_words: &[CellWord],
        symbols: &mut Dictionary,
    ) -> Result<PreparedStep, OperatorFault> {
        let operation = PreparedNode::from((program, node)).call;
        let name = OperatorName::from(operation);
        let point = OperatorsPoint::PrepareStep(name).into();
        let mut bind = || {
            let data = if let Some(forked) = fork_worker_binding(program, node)? {
                Ok(forked)
            } else if let Call::Replace(arguments) = operation {
                Ok(BoundOperation::Pattern(compile_cached(
                    program,
                    &arguments.pattern,
                )))
            } else if let Call::SourceMatches(arguments) = operation {
                Ok(BoundOperation::Pattern(compile_cached(
                    program,
                    &arguments.pattern,
                )))
            } else if let Call::Select(arguments) = operation {
                let resolver = &self.binder;
                let mut binder = SelectBinder::from(arguments);
                let mut compiled = None;
                loop {
                    match resolver.bind_select_step(
                        &mut binder,
                        compiled.take().into(),
                        inputs,
                        symbols,
                    ) {
                        Ok(SelectBindStep::Done(bound)) => {
                            let values = match bound.columns {
                                BoundColumns::All => all_selected_columns(inputs)?,
                                BoundColumns::Items(items) => items,
                            };
                            break Ok(BoundOperation::Select(self.build_selection(
                                program,
                                node,
                                inputs,
                                bound.condition,
                                values,
                                bound.admission,
                            )));
                        }
                        Ok(SelectBindStep::NeedGlobs(patterns)) => {
                            let bound =
                                if let Some(cached) = lookup_cached_globs(program, &patterns) {
                                    Ok(cached)
                                } else {
                                    let fresh = self.compare.bind_globs(&patterns);
                                    store_cached_globs(program, &patterns, &fresh);
                                    fresh
                                };
                            compiled = Some(bound);
                        }
                        Ok(SelectBindStep::NeedLiteral(function, pattern)) => {
                            let bound = if let Some(cached) =
                                lookup_cached_literal(program, function, &pattern)
                            {
                                cached
                            } else {
                                let fresh = self
                                    .compare
                                    .bind(function, pattern.as_ref().as_bytes().into());
                                store_cached_literal(program, function, &pattern, &fresh);
                                fresh
                            };
                            compiled = Some(bound);
                        }
                        Err(fault) => break Err(fault),
                    }
                }
            } else {
                let step = self.bind_item(operation, inputs, symbols)?;
                if step.as_ref().name != name {
                    return Err(OperatorFault::WrongBinding);
                }
                return Ok(step);
            };
            Ok(PreparedStep::from((name, data?)))
        };
        if matches!(operation, Call::Select(_)) {
            // Track the vocabulary available for kind predicates at selection binding.
            let counts = [MeasurementCount {
                name: stringify!(kind_words).into(),
                value: u64::try_from(kind_words.len()).unwrap_or(u64::MAX).into(),
            }];
            self.kit.measure_with_counts(point, &counts, || {
                let result = bind();
                self.kit.outcome(
                    point,
                    if result.is_ok() {
                        stringify!(Succeeded)
                    } else {
                        stringify!(Failed)
                    }
                    .into(),
                );
                result
            })
        } else {
            self.kit.measure_result(point, bind)
        }
    }
}

impl<S: Tables> Debug for KernelRun<'_, S> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(KernelRun))
            .field(stringify!(node), &self.node)
            .field(stringify!(rows_in), &self.rows_in)
            .field(
                stringify!(excluded_keys),
                &self.excluded.map(<[CellWord]>::len),
            )
            .finish_non_exhaustive()
    }
}

impl From<&PreparedStep> for OperatorName {
    fn from(step: &PreparedStep) -> Self {
        step.as_ref().name
    }
}
