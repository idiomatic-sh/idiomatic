//! Operator catalog identity lookup, item binding, regex compilation, and `Swapped` routing.
use crate::compare::types::LiteralText;
use crate::kernels::concepts::binding::interface::KernelPrepare;
use crate::kernels::concepts::recipe::types::{BoundOperation, PreparedStep};
use crate::kernels::interface::Kernels;
use crate::kernels::types::{KernelRun, Swapped};
use crate::operator_catalog::collections::operators;
use crate::operator_catalog::collections::operators::interface::OperatorsItem as _;
use crate::operator_catalog::concepts::name::types::OperatorName;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::OperatorCall as Call;
use crate::prepare::concepts::steps::types::PlanNodeId;
use crate::prepare::service::call;
use crate::prepare::types::PreparedProgram;
use crate::run::concepts::resources::interface::Resources;
use crate::run::interface::PlanInputs;
use crate::run::service::RunService;
use crate::stops::interface::Stops;
use instrumentation::Instruments;
use ryo_symbols::Intern;
use ryo_table::{CellWord, Shape, Tables};

/// Derive dispatch for the actual item collection.
macro_rules! identity {
    ($( $variant:ident($arguments:ident) => $module:ident, $word:literal; )+) => {
        /// Map an authored operator call to its canonical operator name.
        pub(crate) fn identity(call: &Call) -> OperatorName {
            match call { $(Call::$variant(_) => operators::$module::item::$variant::NAME,)+ }
        }
        /// Bind a non-`Select` operator call against its source schemas.
        pub(crate) fn bind_item(call: &Call, inputs: &[&Shape], symbols: &mut impl Intern)
            -> Result<BoundOperation, OperatorFault> {
            match call {
                $(Call::$variant(arguments) => operators::$module::item::$variant::prepare(arguments, inputs, symbols),)+
            }
        }
    }
}
crate::operator_catalog::schema::collection!(identity);

/// Retain the original pattern and parser diagnostic on failure.
pub(crate) fn compile(pattern: &LiteralText) -> Result<regex::bytes::Regex, OperatorFault> {
    regex::bytes::Regex::new(pattern.as_ref()).map_err(|error| OperatorFault::InvalidPattern {
        pattern: pattern.clone(),
        reason: error.to_string().into(),
    })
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

impl<C: crate::compare::interface::Compare + Clone + Send + Sync, I: Instruments> KernelPrepare
    for crate::kernels::service::KernelsService<C, I>
{
    fn prepare(
        &self,
        program: &PreparedProgram,
        node: PlanNodeId,
        inputs: &[&Shape],
        _kinds: &[CellWord],
        symbols: &mut impl Intern,
    ) -> Result<PreparedStep, OperatorFault> {
        use crate::compare::concepts::binding::schema::{BoundColumns, SelectBindStep};
        use crate::compare::concepts::binding::service::{begin_select, step_select};
        use crate::kernels::concepts::select::service as select_kernel;
        use crate::kernels::service::{compare_of, instruments_of};
        let operation = call(program, node);
        let name = identity(operation);
        let start =
            instruments_of(self).enter(crate::run::types::OperatorsPoint::PrepareStep(name).into());
        let data = if let Some(forked) = select_kernel::fork_worker_binding(program, node)? {
            Ok(forked)
        } else if let Call::Select(arguments) = operation {
            let mut binder = begin_select(arguments);
            let mut compiled = None;
            loop {
                match step_select(&mut binder, compiled.take(), inputs, symbols) {
                    Ok(SelectBindStep::Done(bound)) => {
                        let values = match bound.columns {
                            BoundColumns::All => select_kernel::all_selected_columns(inputs)?,
                            BoundColumns::Items(items) => items,
                        };
                        break Ok(BoundOperation::Select(select_kernel::build_selection(
                            inputs,
                            bound.condition,
                            values,
                            bound.admission,
                        )));
                    }
                    Ok(SelectBindStep::NeedGlobs(patterns)) => {
                        compiled = Some(compare_of(self).bind_globs(&patterns));
                    }
                    Ok(SelectBindStep::NeedLiteral(function, pattern)) => {
                        compiled = Some(
                            compare_of(self).bind(function, pattern.as_ref().as_bytes().into()),
                        );
                    }
                    Err(fault) => break Err(fault),
                }
            }
        } else {
            bind_item(operation, inputs, symbols)
        };
        instruments_of(self).leave(start, &[]);
        Ok(select_kernel::wrap_step(name, data?))
    }
}
