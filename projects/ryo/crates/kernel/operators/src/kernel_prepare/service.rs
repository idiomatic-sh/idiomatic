//! Route each operation to its selected binder and executor.
use super::interface::KernelPrepareServicePort;
use crate::compare::collections::functions::interface::ScalarFamily;
use crate::kernels::interface::KernelsServicePort;
use crate::kernels::types::{KernelRun, PreparedStep};
use crate::operator_catalog::collections::operators::interface::OperatorShape;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::service as operator_catalog;
use crate::operator_catalog::types::{OperatorCall as Call, OperatorName};
use crate::prepare::service as prepare;
use crate::prepare::types::PreparedProgram;
use crate::run::concepts::resources::interface::Resources;
use crate::run::concepts::run_driver::interface::RunDriverServicePort;
use crate::run::interface::PlanInputs;
use crate::steps::types::PlanNodeId;
use instrumentation::Instruments;
use ryo_symbols::intern::types::Dictionary;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::CellWord;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Bind one operator to a replacement without changing the other kernels.
#[derive(Clone, Debug)]
pub(super) struct KernelPrepareService<K, X, I> {
    /// Handles all operators except the selected name.
    primary: K,
    /// Identity shared by preparation and execution.
    name: OperatorName,
    /// Handles the selected operation.
    replacement: X,
    /// Record the selected branch on the composing worker.
    kit: I,
}

impl<K, X, I: Instruments> KernelPrepareService<K, X, I> {
    /// Keep both implementations and the same routing decision for the worker's lifetime.
    pub(super) const fn new(primary: K, name: OperatorName, replacement: X, kit: I) -> Self {
        Self {
            primary,
            name,
            replacement,
            kit,
        }
    }
}

impl<I: Instruments, K: KernelPrepareServicePort, X: KernelPrepareServicePort> OperatorShape<Call>
    for KernelPrepareService<K, X, I>
{
    fn shape_of(&self, call: &Call, inputs: &[&Shape]) -> Result<Shape, OperatorFault> {
        self.kit.measure_result(
            concat!(module_path!(), stringify!(::shape_of)).into(),
            || {
                if operator_catalog::identity(call) == self.name {
                    self.replacement.shape_of(call, inputs)
                } else {
                    self.primary.shape_of(call, inputs)
                }
            },
        )
    }
}
impl<I: Instruments, K: ScalarFamily, X: ScalarFamily<Selection = K::Selection>> ScalarFamily
    for KernelPrepareService<K, X, I>
{
    type Selection = K::Selection;
}
impl<I: Instruments, K: KernelPrepareServicePort, X: KernelPrepareServicePort>
    KernelPrepareServicePort for KernelPrepareService<K, X, I>
{
    fn prepare(
        &self,
        program: &PreparedProgram,
        node: PlanNodeId,
        inputs: &[&Shape],
        kind_words: &[CellWord],
        symbols: &mut Dictionary,
    ) -> Result<PreparedStep, OperatorFault> {
        self.kit.measure_result(
            concat!(module_path!(), stringify!(::prepare)).into(),
            || {
                if operator_catalog::identity(prepare::call(program, node)) == self.name {
                    self.replacement
                        .prepare(program, node, inputs, kind_words, symbols)
                } else {
                    self.primary
                        .prepare(program, node, inputs, kind_words, symbols)
                }
            },
        )
    }
}

impl<I: Instruments, Store: Tables, K: KernelsServicePort<Store>, X: KernelsServicePort<Store>>
    KernelsServicePort<Store> for KernelPrepareService<K, X, I>
{
    fn kernel<D, P, R>(
        &self,
        step: &PreparedStep,
        run: &mut KernelRun<'_, D, Store, P, R>,
    ) -> Result<(), OperatorFault>
    where
        D: RunDriverServicePort<Store>,
        P: PlanInputs<Store>,
        R: Resources,
    {
        self.kit
            .measure_result(concat!(module_path!(), stringify!(::kernel)).into(), || {
                if step.as_ref().name == self.name {
                    self.replacement.kernel(step, run)
                } else {
                    self.primary.kernel(step, run)
                }
            })
    }
}
