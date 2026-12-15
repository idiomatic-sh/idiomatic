//! Operator catalog identity lookup, item binding, regex compilation, and `Swapped` routing.
use crate::compare::types::LiteralText;
use crate::kernels::concepts::binding::interface::KernelPrepare;
use crate::kernels::concepts::recipe::types::{BoundOperation, PreparedStep};
use crate::kernels::interface::Kernels;
use crate::kernels::types::{KernelRun, Swapped};
use crate::operator_catalog::collections::operators::interface::{
    OperatorBindings, OperatorRecipeServicePort as _,
};
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::service::identity;
use crate::operator_catalog::types::OperatorCall as Call;
use crate::prepare::service::call;
use crate::prepare::types::PreparedProgram;
use crate::run::concepts::resources::interface::Resources;
use crate::run::interface::PlanInputs;
use crate::run::service::RunService;
use crate::steps::types::PlanNodeId;
use crate::stops::interface::Stops;
use instrumentation::Instruments;

use ryo_table::{
    table::{schema::Shape, types::CellWord},
    worker_tables::interface::WorkerTablesServicePort as Tables,
};

/// Retain the original pattern and parser diagnostic on failure.
pub(crate) fn compile(pattern: &LiteralText) -> Result<regex::bytes::Regex, OperatorFault> {
    regex::bytes::Regex::new(pattern.as_ref()).map_err(|error| {
        OperatorFault::InvalidPattern(Box::new(
            crate::operator_catalog::errors::InvalidPatternFault {
                pattern: pattern.clone(),
                reason: error.to_string().into(),
            },
        ))
    })
}

/// Look up or compile a byte regex inside the per-prepare pattern cache when present.
fn compile_cached(
    program: &PreparedProgram,
    pattern: &LiteralText,
) -> Result<regex::bytes::Regex, OperatorFault> {
    let Some(cache) = &program.as_ref().compile_cache else {
        return compile(pattern);
    };
    let bytes = pattern.as_ref().as_bytes();
    let mut guard = cache
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(cached) = guard.raw_regexes.get(bytes) {
        return cached.clone();
    }
    let compiled = compile(pattern);
    let _prior = guard.raw_regexes.insert(
        crate::compare::schema::PatternBytes(Box::from(bytes)),
        compiled.clone(),
    );
    compiled
}

/// Look up a cached single-pattern scalar predicate inside `program`'s per-prepare cache.
fn lookup_cached_literal(
    program: &PreparedProgram,
    function: crate::compare::types::Function,
    pattern: &LiteralText,
) -> Option<Result<crate::compare::types::BoundComparison, OperatorFault>> {
    use crate::compare::types::{BoundComparison, BoundPredicate, Function};
    let cache = program.as_ref().compile_cache.as_ref()?;
    let bytes = pattern.as_ref().as_bytes();
    let guard = cache
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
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
    function: crate::compare::types::Function,
    pattern: &LiteralText,
    compiled: &Result<crate::compare::types::BoundComparison, OperatorFault>,
) {
    use crate::compare::types::{BoundPredicate, Function};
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
                let mut guard = cache
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                let _prior = guard.matches.insert(
                    crate::compare::schema::PatternBytes(Box::from(bytes)),
                    entry,
                );
            }
        }
        Function::GlobAny => {
            if let Ok(bound) = compiled
                && let BoundPredicate::Globs(globs) = bound.as_ref()
            {
                let mut guard = cache
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                let _prior = guard.single_globs.insert(
                    crate::compare::schema::PatternBytes(Box::from(bytes)),
                    globs.clone(),
                );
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
) -> Option<crate::compare::types::BoundComparison> {
    use crate::compare::types::{BoundComparison, BoundPredicate};
    let cache = program.as_ref().compile_cache.as_ref()?;
    let guard = cache
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    guard
        .multi_globs
        .get(patterns)
        .map(|globs| BoundComparison::from(BoundPredicate::Globs(globs.clone())))
}

/// Store a compiled multi-pattern glob set inside `program`'s per-prepare cache.
fn store_cached_globs(
    program: &PreparedProgram,
    patterns: &[LiteralText],
    compiled: &Result<crate::compare::types::BoundComparison, OperatorFault>,
) {
    use crate::compare::types::BoundPredicate;
    let Some(cache) = program.as_ref().compile_cache.as_ref() else {
        return;
    };
    if let Ok(bound) = compiled
        && let BoundPredicate::Globs(globs) = bound.as_ref()
    {
        let mut guard = cache
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let _prior = guard.multi_globs.insert(
            crate::compare::schema::GlobPatternList(Box::from(patterns)),
            globs.clone(),
        );
    }
}

impl<K: KernelPrepare, X: KernelPrepare>
    crate::operator_catalog::collections::operators::interface::OperatorShape<Call>
    for Swapped<K, X>
{
    fn shape_of(&self, call: &Call, inputs: &[&Shape]) -> Result<Shape, OperatorFault> {
        if identity(call) == self.as_ref().name {
            self.as_ref().replacement.shape_of(call, inputs)
        } else {
            self.as_ref().primary.shape_of(call, inputs)
        }
    }
}
impl<
    K: crate::compare::collections::functions::interface::ScalarFamily,
    X: crate::compare::collections::functions::interface::ScalarFamily<Selection = K::Selection>,
> crate::compare::collections::functions::interface::ScalarFamily for Swapped<K, X>
{
    type Selection = K::Selection;
}
impl<K: KernelPrepare, X: KernelPrepare> KernelPrepare for Swapped<K, X> {
    fn prepare(
        &self,
        program: &PreparedProgram,
        node: PlanNodeId,
        inputs: &[&Shape],
        kind_words: &[CellWord],
        symbols: &mut ryo_symbols::intern::types::Dictionary,
    ) -> Result<PreparedStep, OperatorFault> {
        if identity(call(program, node)) == self.as_ref().name {
            self.as_ref()
                .replacement
                .prepare(program, node, inputs, kind_words, symbols)
        } else {
            self.as_ref()
                .primary
                .prepare(program, node, inputs, kind_words, symbols)
        }
    }
}

impl<Store: Tables, K: Kernels<Store>, X: Kernels<Store>> Kernels<Store> for Swapped<K, X> {
    fn kernel<N, T, I, P, R>(
        &self,
        step: &PreparedStep,
        run: &mut KernelRun<'_, RunService<N, T, I>, Store, P, R>,
    ) -> Result<(), OperatorFault>
    where
        N: Kernels<Store>,
        T: Stops<Store>,
        I: Instruments,
        P: PlanInputs<Store>,
        R: Resources,
    {
        if step.as_ref().name == self.as_ref().name {
            self.as_ref().replacement.kernel(step, run)
        } else {
            self.as_ref().primary.kernel(step, run)
        }
    }
}

impl<D, S: Tables, P, R> std::fmt::Debug for KernelRun<'_, D, S, P, R> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct(stringify!(KernelRun))
            .field(stringify!(node), &self.as_ref().node)
            .field(stringify!(rows_in), &self.as_ref().rows_in)
            .field(
                stringify!(excluded_keys),
                &self.as_ref().excluded.map(<[CellWord]>::len),
            )
            .finish_non_exhaustive()
    }
}

impl<
    C: crate::compare::interface::CompareServicePort + Clone + Send + Sync,
    I: Instruments,
    Ops: OperatorBindings<Call> + Clone + Send + Sync,
    Fns: crate::compare::concepts::scalar_selection::interface::ScalarSelectionServicePort
        + Clone
        + Send
        + Sync,
    Words: ryo_symbols::intern::interface::InternServicePort,
> KernelPrepare for crate::kernels::service::KernelsService<C, I, Words, Ops, Fns>
{
    fn prepare(
        &self,
        program: &PreparedProgram,
        node: PlanNodeId,
        inputs: &[&Shape],
        _kinds: &[CellWord],
        symbols: &mut ryo_symbols::intern::types::Dictionary,
    ) -> Result<PreparedStep, OperatorFault> {
        use crate::compare::concepts::binding::interface::BindingServicePort as _;
        use crate::compare::concepts::binding::schema::SelectBinder;
        use crate::compare::concepts::binding::schema::{BoundColumns, SelectBindStep};
        use crate::kernels::concepts::select::interface::SelectServicePort as _;
        use crate::kernels::concepts::select::service as select_kernel;
        use crate::operator_catalog::concepts::observation::interface::ObservationServicePort as _;
        let operation = call(program, node);
        let name = identity(operation);
        self.operation_observer().measure_result(
            crate::run::types::OperatorsPoint::PrepareStep(name).into(),
            || {
                let data = if let Some(forked) = select_kernel::fork_worker_binding(program, node)?
                {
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
                    use crate::compare::concepts::kernel_binding::interface::KernelBindingServicePort as _;
                    let resolver = self.select_resolver();
                    let mut binder = SelectBinder::from(arguments);
                    let mut compiled = None;
                    loop {
                        match resolver.bind_select_step(
                            &mut binder,
                            compiled.take(),
                            inputs,
                            symbols,
                        ) {
                            Ok(SelectBindStep::Done(bound)) => {
                                let values = match bound.columns {
                                    BoundColumns::All => {
                                        select_kernel::all_selected_columns(inputs)?
                                    }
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
                                        let fresh = self.comparison().bind_globs(&patterns);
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
                                        .comparison()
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
                Ok(select_kernel::wrap_step(name, data?))
            },
        )
    }
}
