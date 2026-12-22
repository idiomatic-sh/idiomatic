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
use crate::compare::schema::{GlobPatternList, PatternBytes, PatternCache};
use crate::compare::types::{BoundComparison, BoundPredicate, Function, LiteralText, Scalar};
use crate::kernel_prepare::interface::OperatorShapeServicePort;
use crate::kernel_prepare::types::{
    BinderId, BuiltStep, CompileScopeId, PreparedStep, ScopeSequence,
};
use crate::kernels::concepts::recipe::interface::RecipeServicePort;
use crate::kernels::concepts::recipe::types::{BoundOperation, RecipeScope, StepRecipe};
use crate::kernels::concepts::select_uniqueness::{
    interface::SelectUniquenessServicePort,
    schema::{BoundProjection, BoundProjectionFacts},
    types::RowDelivery,
};
use crate::kernels::concepts::selection_access::{
    interface::SelectionAccessServicePort,
    types::{AccessPath, PredicateAdmission},
};
use crate::kernels::concepts::selection_compiler::interface::SelectionCompilerServicePort;
use crate::kernels::concepts::selection_compiler::types::{
    BoundProjectionValues, DeferredAdmission, SelectionTarget,
};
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
use crate::operator_catalog::types::{OperatorCall as Call, OperatorName, SelectArguments};
use crate::prepare::types::{PreparedNode, PreparedProgram};
use crate::run::types::OperatorsPoint;
use crate::scalar_bindings::interface::ScalarBindingsServicePort;
use crate::scalar_selection::interface::ScalarSelectionServicePort;
use crate::steps::schema::NodeAddress;
use crate::steps::types::PlanNodeId;
use instrumentation::{Instruments, MeasurementCount};
use regex::bytes::Regex;
use rustc_hash::FxHashSet;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use std::collections::hash_map::RandomState;
use std::fmt::{Debug, Formatter, Result as FmtResult};
use std::hash::BuildHasher as _;

use ryo_symbols::intern::types::Dictionary;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::CellWord;
#[cfg(test)]
use ryo_table::table::types::Count;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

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

/// Package a bound operation into a `BuiltStep` with graph or worker scope.
impl From<(OperatorName, BoundOperation)> for BuiltStep {
    fn from((name, data): (OperatorName, BoundOperation)) -> Self {
        let worker_scoped = matches!(&data, BoundOperation::Pattern(Ok(_)))
            || matches!(&data, BoundOperation::Select(sel) if Option::<&BoundComparison>::from(sel).is_some());
        Self(PreparedStep(StepRecipe {
            name,
            scope: if worker_scoped {
                RecipeScope::Worker
            } else {
                RecipeScope::Graph
            },
            data,
        }))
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
        .filter(|step| step.as_ref().0.scope == RecipeScope::Worker)
        .map(|step| &step.as_ref().0.data);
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

/// One live per-prepare pattern cache keyed by a binder-assigned `CompileScopeId`.
struct ScopedPatternCache {
    /// Stable binder-assigned identifier for the active `PrepareService::bind_steps` pass.
    id: CompileScopeId,
    /// Deduplicated compiled regexes and glob sets for `id`.
    cache: PatternCache,
}

/// Compile immutable recipes using the same catalog and expression policy as execution.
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
    /// Stable per-binder identifier shared across clones of this binder.
    binder_id: BinderId,
    /// Shared monotonic domain identifier counter across clones of this binder.
    next_scope: Arc<AtomicU64>,
    /// Active per-prepare pattern deduplication caches keyed by `CompileScopeId`.
    compile_caches: Arc<Mutex<Vec<ScopedPatternCache>>>,
}

impl<C: Clone, I: Clone, Binder: Clone, Select: Clone, Uniqueness: Clone, Ops: Clone> Clone
    for RecipeBindingService<C, I, Binder, Select, Uniqueness, Ops>
{
    fn clone(&self) -> Self {
        Self {
            select: self.select.clone(),
            uniqueness: self.uniqueness.clone(),
            compare: self.compare.clone(),
            binder: self.binder.clone(),
            operators: self.operators.clone(),
            kit: self.kit.clone(),
            binder_id: self.binder_id,
            next_scope: Arc::clone(&self.next_scope),
            compile_caches: Arc::clone(&self.compile_caches),
        }
    }
}

impl<C, I, Binder, Select, Uniqueness, Ops>
    RecipeBindingService<C, I, Binder, Select, Uniqueness, Ops>
{
    /// Count active compile-cache entries retained on this binder for test assertions.
    #[cfg(test)]
    pub(super) fn compile_cache_len(&self) -> Count {
        Count::from(
            self.compile_caches
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .len(),
        )
    }

    /// Look up or compile a byte regex inside the per-prepare pattern cache when active.
    fn compile_cached(
        &self,
        scope: Option<CompileScopeId>,
        pattern: &LiteralText,
    ) -> Result<Regex, OperatorFault> {
        let Some(id) = scope else {
            return ByteMatcher::try_from(pattern).map(Regex::from);
        };
        let bytes = pattern.as_ref().as_bytes();
        let mut guard = self
            .compile_caches
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let Some(entry) = guard.iter_mut().find(|entry| entry.id == id) else {
            drop(guard);
            return ByteMatcher::try_from(pattern).map(Regex::from);
        };
        if let Some(cached) = entry.cache.raw_regexes.get(bytes) {
            return cached.clone();
        }
        let compiled = ByteMatcher::try_from(pattern).map(Regex::from);
        let _prior = entry
            .cache
            .raw_regexes
            .insert(PatternBytes(Box::from(bytes)), compiled.clone());
        compiled
    }

    /// Look up a cached single-pattern scalar predicate inside the per-prepare cache.
    fn lookup_cached_literal(
        &self,
        scope: Option<CompileScopeId>,
        function: Function,
        pattern: &LiteralText,
    ) -> Option<Result<BoundComparison, OperatorFault>> {
        let id = scope?;
        let bytes = pattern.as_ref().as_bytes();
        let guard = self
            .compile_caches
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let cache = &guard.iter().find(|entry| entry.id == id)?.cache;
        match function {
            Function::Matches => cache.matches.get(bytes).map(|entry| {
                entry
                    .clone()
                    .map(BoundPredicate::Regex)
                    .map(BoundComparison)
            }),
            Function::GlobAny => cache
                .single_globs
                .get(bytes)
                .map(|globs| Ok(BoundComparison(BoundPredicate::Globs(globs.clone())))),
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

    /// Store a compiled single-pattern scalar predicate inside the per-prepare cache.
    fn store_cached_literal(
        &self,
        scope: Option<CompileScopeId>,
        function: Function,
        pattern: &LiteralText,
        compiled: &Result<BoundComparison, OperatorFault>,
    ) {
        let Some(id) = scope else {
            return;
        };
        let bytes = pattern.as_ref().as_bytes();
        let mut guard = self
            .compile_caches
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let Some(entry) = guard.iter_mut().find(|entry| entry.id == id) else {
            return;
        };
        let cache = &mut entry.cache;
        match function {
            Function::Matches => {
                let stored = match compiled {
                    Ok(bound) => match &bound.0 {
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
                if let Some(item) = stored {
                    let _prior = cache.matches.insert(PatternBytes(Box::from(bytes)), item);
                }
            }
            Function::GlobAny => {
                if let Ok(bound) = compiled
                    && let BoundPredicate::Globs(globs) = &bound.0
                {
                    let _prior = cache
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

    /// Look up a cached multi-pattern glob set inside the per-prepare cache.
    fn lookup_cached_globs(
        &self,
        scope: Option<CompileScopeId>,
        patterns: &[LiteralText],
    ) -> Option<BoundComparison> {
        let id = scope?;
        let guard = self
            .compile_caches
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        guard
            .iter()
            .find(|entry| entry.id == id)?
            .cache
            .multi_globs
            .get(patterns)
            .map(|globs| BoundComparison(BoundPredicate::Globs(globs.clone())))
    }

    /// Store a compiled multi-pattern glob set inside the per-prepare cache.
    fn store_cached_globs(
        &self,
        scope: Option<CompileScopeId>,
        patterns: &[LiteralText],
        compiled: &Result<BoundComparison, OperatorFault>,
    ) {
        let Some(id) = scope else {
            return;
        };
        if let Ok(bound) = compiled
            && let BoundPredicate::Globs(globs) = &bound.0
        {
            let mut guard = self
                .compile_caches
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            if let Some(entry) = guard.iter_mut().find(|entry| entry.id == id) {
                let _prior = entry
                    .cache
                    .multi_globs
                    .insert(GlobPatternList(Box::from(patterns)), globs.clone());
            }
        }
    }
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
            binder_id: BinderId(RandomState::new().hash_one(0_u8)),
            next_scope: Arc::new(AtomicU64::new(1)),
            compile_caches: Arc::new(Mutex::new(Vec::new())),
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

                Ok(BuiltStep::from((OperatorName::Rows, BoundOperation::Rows(rows.into()))).0)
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
    C: ScalarBindingsServicePort<Selection: ScalarSelectionServicePort>,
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
        target: SelectionTarget<'_>,
        shapes: &[&Shape],
        condition: Scalar,
        values: BoundProjectionValues,
        admission: DeferredAdmission,
        symbols: &Dictionary,
    ) -> Selection {
        let projection = BoundProjectionFacts {
            program: target.program,
            node: target.node,
            shapes,
            condition: &condition,
            values: &values.0,
        };
        let multiplicity = match self
            .uniqueness
            .select_multiplicity(BoundProjection::from(projection).0)
        {
            RowDelivery::All => Multiplicity::All,
            RowDelivery::Distinct => Multiplicity::Distinct,
        };
        let SelectionPolicies { planner, access } = &self.select;
        let candidates = planner.plan_candidates(
            (&condition, self.compare.selected_functions()).into(),
            shapes.len().into(),
            symbols,
        );
        let admission = match admission {
            DeferredAdmission::Admitted => None,
            DeferredAdmission::Deferred(fault) => Some(fault),
        };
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
            values: values.0,
            condition,
            multiplicity,
        }
    }
}

impl<C, I, Binder, Planner, Select, Uniqueness, Ops>
    RecipeBindingService<C, I, Binder, SelectionPolicies<Planner, Select>, Uniqueness, Ops>
where
    C: CompareServicePort
        + EvaluationBindingServicePort
        + ScalarBindingsServicePort<Selection: ScalarSelectionServicePort>
        + Clone
        + Send
        + Sync,
    Binder: BindingServicePort,
    Planner: SelectExecutionServicePort,
    Select: SelectionAccessServicePort,
    Uniqueness: SelectUniquenessServicePort,
{
    /// Resolve one `Select` step using the worker's compile-time comparison cache.
    fn bind_select(
        &self,
        program: &PreparedProgram,
        node: PlanNodeId,
        scope: Option<CompileScopeId>,
        arguments: &SelectArguments,
        inputs: &[&Shape],
        symbols: &mut Dictionary,
    ) -> Result<BoundOperation, OperatorFault> {
        let mut binder = SelectBinder::from(arguments);
        let mut compiled = None;
        loop {
            match self
                .binder
                .bind_select_step(&mut binder, compiled.take().into(), inputs, symbols)
            {
                Ok(SelectBindStep::Done(bound)) => {
                    let values = match bound.columns {
                        BoundColumns::All => all_selected_columns(inputs)?,
                        BoundColumns::Items(items) => items,
                    };
                    break Ok(BoundOperation::Select(
                        self.build_selection(
                            SelectionTarget { program, node },
                            inputs,
                            bound.condition,
                            BoundProjectionValues(values),
                            bound
                                .admission
                                .map_or(DeferredAdmission::Admitted, DeferredAdmission::Deferred),
                            symbols,
                        ),
                    ));
                }
                Ok(SelectBindStep::NeedGlobs(patterns)) => {
                    let bound = if let Some(cached) = self.lookup_cached_globs(scope, &patterns) {
                        Ok(cached)
                    } else {
                        let fresh = self.compare.bind_globs(&patterns);
                        self.store_cached_globs(scope, &patterns, &fresh);
                        fresh
                    };
                    compiled = Some(bound);
                }
                Ok(SelectBindStep::NeedLiteral(function, pattern)) => {
                    let bound = if let Some(cached) =
                        self.lookup_cached_literal(scope, function, &pattern)
                    {
                        cached
                    } else {
                        let fresh = self
                            .compare
                            .bind(function, pattern.as_ref().as_bytes().into());
                        self.store_cached_literal(scope, function, &pattern, &fresh);
                        fresh
                    };
                    compiled = Some(bound);
                }
                Err(fault) => break Err(fault),
            }
        }
    }
}

impl<C, I, Binder, Planner, Select, Uniqueness, Ops> RecipeBindingServicePort
    for RecipeBindingService<C, I, Binder, SelectionPolicies<Planner, Select>, Uniqueness, Ops>
where
    C: CompareServicePort
        + EvaluationBindingServicePort
        + ScalarBindingsServicePort<Selection: ScalarSelectionServicePort>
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
    fn begin_compile_scope(&self) -> CompileScopeId {
        let id = CompileScopeId {
            owner: self.binder_id,
            sequence: ScopeSequence(self.next_scope.fetch_add(1, Ordering::Relaxed)),
        };
        let mut guard = self
            .compile_caches
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        guard.push(ScopedPatternCache {
            id,
            cache: PatternCache::default(),
        });
        id
    }

    fn end_compile_scope(&self, scope: CompileScopeId) {
        let mut guard = self
            .compile_caches
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        guard.retain(|entry| entry.id != scope);
    }

    fn bind(
        &self,
        program: &PreparedProgram,
        node: PlanNodeId,
        inputs: &[&Shape],
        kind_words: &[CellWord],
        symbols: &mut Dictionary,
    ) -> Result<PreparedStep, OperatorFault> {
        let scope = program.as_ref().compile_scope;
        let operation = PreparedNode::from((program, node)).call;
        let name = OperatorName::from(operation);
        let point = OperatorsPoint::PrepareStep(name).into();
        let mut bind = || {
            let data = if let Some(forked) = fork_worker_binding(program, node)? {
                Ok(forked)
            } else if let Call::Replace(arguments) = operation {
                Ok(BoundOperation::Pattern(
                    self.compile_cached(scope, &arguments.pattern),
                ))
            } else if let Call::SourceMatches(arguments) = operation {
                Ok(BoundOperation::Pattern(
                    self.compile_cached(scope, &arguments.pattern),
                ))
            } else if let Call::Select(arguments) = operation {
                self.bind_select(program, node, scope, arguments, inputs, symbols)
            } else {
                let step = self.bind_item(operation, inputs, symbols)?;
                if step.0.name != name {
                    return Err(OperatorFault::WrongBinding);
                }
                return Ok(step);
            };
            Ok(BuiltStep::from((name, data?)).0)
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
        step.0.name
    }
}
