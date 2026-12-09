//! Bind immutable operator ordinals and invoke the selected implementation.
use crate::compare::concepts::binding::interface::ScalarCompare;
use crate::compare::interface::Compare;
use crate::kernels::concepts::binding::interface::{KernelOps, KernelPrepare};
use crate::kernels::concepts::recipe::types::BoundOperation;
use crate::kernels::concepts::recipe::types::{PreparedStep, RecipeScope};
use crate::kernels::types::{Replacements, Swapped};
use crate::operator_catalog::collections::operators;
use crate::operator_catalog::concepts::name::types::OperatorName;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::OperatorCall;
use crate::prepare::concepts::steps::types::PlanNodeId;
use crate::prepare::service::call;
use crate::prepare::types::PreparedProgram;
use crate::run::concepts::inputs::service::read_input;
use crate::run::service::publish;

use crate::run::types::OperatorsPoint;
use instrumentation::Instruments;
use ryo_symbols::Intern;
use ryo_table::{CellWord, Shape};
/// Concrete kernel set shared by all nodes of one graph.
#[derive(Clone, Debug)]
pub struct KernelsService<C, I> {
    /// Scalar evaluation supplied by the composition root.
    compare: C,
    /// Observer supplied by the composition root.
    instruments: I,
}
impl<C: Compare + Clone + Send + Sync, I: Instruments> KernelsService<C, I> {
    /// Install the comparison binder and instrumentation once.
    pub fn new(compare: C, instruments: I) -> Self {
        Self {
            compare,
            instruments,
        }
    }
}
impl<C, I> KernelsService<C, I> {
    /// Replace precisely one operator's preparation and execution.
    pub fn with<X>(self, name: OperatorName, replacement: X) -> Swapped<Self, X>
    where
        X: KernelPrepare,
    {
        ::core::convert::From::from(Replacements {
            primary: self,
            name,
            replacement,
        })
    }
}
/// Chain a second replacement without erasing the nested types.
pub fn with<K, X, Y>(
    primary: Swapped<K, X>,
    name: OperatorName,
    replacement: Y,
) -> Swapped<Swapped<K, X>, Y>
where
    Y: KernelPrepare,
{
    ::core::convert::From::from(Replacements {
        primary,
        name,
        replacement,
    })
}
use crate::operator_catalog::collections::operators::interface::OperatorsItem as _;
/// Derive dispatch for the actual item collection.
macro_rules! identity {
    ($( $variant:ident($arguments:ident) => $module:ident, $word:literal; )+) => {
        fn identity(call: &OperatorCall) -> OperatorName {
            match call { $(OperatorCall::$variant(_) => operators::$module::item::$variant::NAME,)+ }
        }
        fn bind_item(call: &OperatorCall, inputs: &[&Shape], compare: &impl ScalarCompare, symbols: &mut impl Intern)
            -> Result<BoundOperation, OperatorFault> {
            match call {
                $(OperatorCall::$variant(arguments) => operators::$module::item::$variant::prepare(arguments, inputs, compare, symbols),)+
            }
        }
    }
}
crate::operator_catalog::schema::collection!(identity);
impl<C: Compare + Clone + Send + Sync, I: Instruments> KernelPrepare for KernelsService<C, I> {
    fn prepare(
        &self,
        program: &PreparedProgram,
        node: PlanNodeId,
        inputs: &[&Shape],
        _kinds: &[CellWord],
        symbols: &mut impl Intern,
    ) -> Result<PreparedStep, OperatorFault> {
        let call = call(program, node);
        let name = identity(call);
        let start = self
            .instruments
            .enter(OperatorsPoint::PrepareStep(name).into());
        let bind = || {
            let data = match program
                .as_ref()
                .nodes
                .get(crate::prepare::concepts::demands::service::plan_index(node).0)
                .ok_or(OperatorFault::NotRun)?
                .binding
                .as_ref()
                .filter(|step| step.as_ref().as_ref().scope == RecipeScope::Worker)
                .map(|step| &step.as_ref().as_ref().data)
            {
                Some(BoundOperation::Select(selection)) => {
                    BoundOperation::Select(operators::select::item::fork(selection))
                }
                Some(BoundOperation::Pattern(pattern)) => BoundOperation::Pattern(pattern.clone()),
                _ => bind_item(call, inputs, &self.compare, symbols)?,
            };
            Ok(PreparedStep::from(
                crate::kernels::concepts::recipe::types::StepRecipe {
                    name,
                    scope: if matches!(&data, BoundOperation::Pattern(Ok(_)))
                        || matches!(&data, BoundOperation::Select(selection) if operators::select::item::matcher(selection).is_some())
                    {
                        RecipeScope::Worker
                    } else {
                        RecipeScope::Graph
                    },
                    data,
                },
            ))
        };
        let mut bind = bind;
        let result = bind();
        self.instruments.leave(start, &[]);
        result
    }
}
impl<K: KernelPrepare, X: KernelPrepare> KernelPrepare for Swapped<K, X> {
    fn prepare(
        &self,
        program: &PreparedProgram,
        node: PlanNodeId,
        inputs: &[&Shape],
        kind_words: &[CellWord],
        symbols: &mut impl Intern,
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

use crate::kernels::interface::Kernels;
use crate::kernels::types::KernelRun;
use crate::run::concepts::resources::interface::Resources;
use crate::run::interface::PlanInputs;
use crate::run::service::RunService;
use crate::stops::interface::Stops;
use ryo_table::Tables;

impl<C: Compare + Clone + Send + Sync, I: Instruments> KernelOps for KernelsService<C, I> {
    type Compare = C;
    type Span = I::Start;
    fn scalar_compare(&self) -> &Self::Compare {
        &self.compare
    }
    fn enter_point(&self, point: OperatorsPoint) -> Self::Span {
        self.instruments.enter(point.into())
    }
    fn leave_point(&self, start: Self::Span) {
        self.instruments.leave(start, &[]);
    }
}

impl<Store: Tables, C: Compare + Clone + Send + Sync, I: Instruments> Kernels<Store>
    for KernelsService<C, I>
{
    fn kernel<N, T, M, P, R>(
        &self,
        step: &PreparedStep,
        run: &mut KernelRun<'_, RunService<N, T, M>, Store, P, R>,
    ) -> Result<(), OperatorFault>
    where
        N: Kernels<Store>,
        T: Stops<Store>,
        M: Instruments,
        P: PlanInputs<Store>,
        R: Resources,
    {
        use crate::kernels::concepts::{
            ordered_sets::service as sets, select::service as select_kernel,
            traversal::service as traversal, unary::service as unary,
        };
        use crate::operator_catalog::types::OperatorCall as Call;
        let run = run.as_mut();
        let step = step.as_ref();
        let index = crate::prepare::concepts::demands::service::plan_index(run.node).0;
        let node = run
            .program
            .as_ref()
            .nodes
            .get(index)
            .ok_or(OperatorFault::NotRun)?;
        let operation = &node.call;
        if step.name != identity(operation) {
            return Err(OperatorFault::WrongOperation);
        }
        if !run
            .buffers
            .as_ref()
            .prepared
            .get(index)
            .is_some_and(Option::is_some)
        {
            return Err(OperatorFault::NotRun);
        }
        match operation {
            Call::Base(_) => {
                let mark = run.buffers.as_ref().temporaries.len();
                let slot = std::cell::OnceCell::new();
                let rows = ryo_table::StoredRead::rows(&read_input(run, 0.into(), &slot)?);
                let result = slot.into_inner().ok_or(OperatorFault::NotRun)?;
                if run.buffers.as_ref().temporaries.len() > mark {
                    drop(run.buffers.as_mut().temporaries.pop());
                    publish(run, result);
                } else if usize::from(rows) == 0 {
                    run.output = crate::run::types::NodeTable::Empty;
                } else {
                    run.output = crate::run::types::NodeTable::Materialized(
                        crate::run::types::TableHandle::Lent(result),
                    );
                }
                Ok(())
            }
            Call::Select(args) => select_kernel::run(self, run, node, step, args),
            Call::Rows(_) => sets::rows(run, step),
            Call::Union(_) => sets::union(run, step),
            Call::Intersection(args) => sets::membership(run, step, args, ryo_table::RowHit::Hit),
            Call::Difference(args) => sets::membership(run, step, args, ryo_table::RowHit::Miss),
            Call::Antijoin(args) => sets::antijoin(self, run, node, args),
            Call::Axis(args) => traversal::axis(run, node, args),
            Call::SubtreeClass(args) => traversal::subtree_class(run, node, args),
            Call::OrderedDfs(args) => traversal::ordered_dfs(run, node, args),
            Call::Worklist(args) => traversal::worklist(run, node, args),
            Call::AsOf(args) => sets::as_of(run, node, args),
            Call::OrderedMatch(args) => sets::ordered_match(run, node, args),
            Call::Capture(_)
            | Call::Closure(_)
            | Call::Cycles(_)
            | Call::Extend(_)
            | Call::FitsRendered(_)
            | Call::Follow(_)
            | Call::GroupCount(_)
            | Call::GroupDigest(_)
            | Call::GroupMax(_)
            | Call::GroupMin(_)
            | Call::GroupOrdinal(_)
            | Call::Order(_)
            | Call::Prefixes(_)
            | Call::Project(_)
            | Call::Rank(_)
            | Call::RenderSyntax(_)
            | Call::Replace(_)
            | Call::SourceMatches(_)
            | Call::SpanBetween(_)
            | Call::SpanBounds(_)
            | Call::Words(_) => unary::run(self, run, node, step),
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

use crate::compare::types::LiteralText;

/// Retain the original pattern and parser diagnostic on failure.
pub(crate) fn compile(pattern: &LiteralText) -> Result<regex::bytes::Regex, OperatorFault> {
    regex::bytes::Regex::new(pattern.as_ref()).map_err(|error| OperatorFault::InvalidPattern {
        pattern: pattern.clone(),
        reason: error.to_string().into(),
    })
}
