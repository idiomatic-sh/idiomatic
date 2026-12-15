//! Operator catalog identity lookup, item binding, regex compilation.
use crate::compare::concepts::binding::interface::BindingServicePort as _;
use crate::compare::concepts::binding::schema::{BoundColumns, SelectBindStep, SelectBinder};
use crate::compare::concepts::kernel_binding::interface::KernelBindingServicePort as _;
use crate::compare::concepts::scalar_selection::interface::ScalarSelectionServicePort;
use crate::compare::interface::CompareServicePort;
use crate::compare::schema::{GlobPatternList, PatternBytes};
use crate::compare::types::{BoundComparison, BoundPredicate, Function, LiteralText, Scalar};
use crate::kernel_prepare::interface::KernelPrepareServicePort;
use crate::kernels::concepts::execution_policies::interface::ExecutionPoliciesServicePort;
use crate::kernels::concepts::recipe::types::BoundOperation;
use crate::kernels::concepts::recipe::types::RecipeScope;
use crate::kernels::concepts::recipe::types::StepRecipe;
use crate::kernels::concepts::select::interface::SelectServicePort;
use crate::kernels::concepts::select_uniqueness::interface::SelectUniquenessServicePort;
use crate::kernels::concepts::selection_compiler::interface::SelectionCompilerServicePort as _;
use crate::kernels::service::KernelsService;
use crate::kernels::types::KernelRun;
use crate::kernels::types::PreparedStep;
use crate::operator_catalog::collections::operators::interface::{
    OperatorBindings, OperatorRecipeServicePort as _,
};
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort as _;
use crate::operator_catalog::concepts::selection_recipe::interface::SelectionRecipeServicePort as _;
use crate::operator_catalog::errors::{InvalidPatternFault, OperatorFault};
use crate::operator_catalog::service as operator_catalog;
use crate::operator_catalog::types::{OperatorCall as Call, OperatorName};
use crate::prepare::types::PreparedNode;
use crate::prepare::types::PreparedProgram;
use crate::run::types::OperatorsPoint;
use crate::steps::types::PlanNodeId;
use instrumentation::Instruments;
use regex::bytes::Regex;
use rustc_hash::FxHashSet;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::intern::types::Dictionary;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::CellWord;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use std::fmt::{Debug, Formatter, Result as FmtResult};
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
            || matches!(&data, BoundOperation::Select(sel) if sel.matcher().is_some());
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
    let Some(bound) = program
        .as_ref()
        .nodes
        .get(crate::prepare::concepts::demands::service::plan_index(node).0)
    else {
        return Err(OperatorFault::NotRun);
    };
    let existing = bound
        .binding
        .as_ref()
        .filter(|step| step.as_ref().as_ref().scope == RecipeScope::Worker)
        .map(|step| &step.as_ref().as_ref().data);
    Ok(match existing {
        Some(BoundOperation::Select(selection)) => Some(BoundOperation::Select(selection.fork())),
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

/// Retain the original pattern and parser diagnostic on failure.
pub(crate) fn compile(pattern: &LiteralText) -> Result<Regex, OperatorFault> {
    Regex::new(pattern.as_ref()).map_err(|error| {
        OperatorFault::InvalidPattern(Box::new(InvalidPatternFault {
            pattern: pattern.clone(),
            reason: error.to_string().into(),
        }))
    })
}

/// Look up or compile a byte regex inside the per-prepare pattern cache when present.
fn compile_cached(
    program: &PreparedProgram,
    pattern: &LiteralText,
) -> Result<Regex, OperatorFault> {
    let Some(cache) = &program.as_ref().compile_cache else {
        return compile(pattern);
    };
    let bytes = pattern.as_ref().as_bytes();
    let mut guard = cache.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(cached) = guard.raw_regexes.get(bytes) {
        return cached.clone();
    }
    let compiled = compile(pattern);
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

impl<
    Policies: ExecutionPoliciesServicePort,
    Select: SelectServicePort,
    Uniqueness: SelectUniquenessServicePort,
    C: CompareServicePort + Clone + Send + Sync,
    I: Instruments,
    Ops: OperatorBindings<Call> + Clone + Send + Sync,
    Fns: ScalarSelectionServicePort + Clone + Send + Sync,
    Words: InternServicePort,
> KernelPrepareServicePort for KernelsService<C, I, Words, Select, Uniqueness, Policies, Ops, Fns>
{
    fn prepare(
        &self,
        program: &PreparedProgram,
        node: PlanNodeId,
        inputs: &[&Shape],
        _kinds: &[CellWord],
        symbols: &mut Dictionary,
    ) -> Result<PreparedStep, OperatorFault> {
        let operation = PreparedNode::from((program, node)).call;
        let name = operator_catalog::identity(operation);
        self.operation_observer()
            .measure_result(OperatorsPoint::PrepareStep(name).into(), || {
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
                Ok(PreparedStep::from((name, data?)))
            })
    }
}
