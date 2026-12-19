//! Calls on each catalog item and its own typed arguments.
use crate::operands::types::StepInputs;
use crate::operator_catalog::concepts::operator_bindings::types::SelectedRecipe;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::OperatorName;
use ryo_table::table::schema::Shape;

/// Row-free operations supplied by each private kernel item.
///
/// The public preparation and execution ports expose the same ownership boundaries that the item
/// implements inside the crate. A kernel must supply its execution step, including when it delegates
/// preparation to another kernel.
///
/// ```compile_fail,E0046
/// # use ryo_operators::kernel_prepare::interface::KernelPrepareServicePort;
/// # use ryo_operators::kernels::interface::KernelsServicePort;
/// # use ryo_operators::{operator_catalog::errors::OperatorFault, steps::types::PlanNodeId, prepare::types::PreparedProgram, kernel_prepare::types::PreparedStep};
/// # #[derive(Clone)]
/// # struct MissingKernel<K>(K);
/// # impl<K: KernelPrepareServicePort> ryo_operators::kernel_prepare::interface::OperatorShapeServicePort<ryo_operators::operator_catalog::types::OperatorCall> for MissingKernel<K> {
/// #     fn shape_of(&self, call: &ryo_operators::operator_catalog::types::OperatorCall, shapes: &[&ryo_table::table::schema::Shape]) -> Result<ryo_table::table::schema::Shape, OperatorFault> { self.0.shape_of(call,shapes) }
/// # }
/// # impl<K: KernelPrepareServicePort> KernelPrepareServicePort for MissingKernel<K> {
/// #     fn begin_compile_scope(&self) -> ryo_operators::kernel_prepare::types::CompileScopeId { self.0.begin_compile_scope() }
/// #     fn end_compile_scope(&self, scope: ryo_operators::kernel_prepare::types::CompileScopeId) { self.0.end_compile_scope(scope); }
/// #     fn prepare(&self, p: &PreparedProgram, n: PlanNodeId, shapes: &[&ryo_table::table::schema::Shape],
/// #         kinds: &[ryo_table::table::types::CellWord], words: &mut ryo_symbols::intern::types::Dictionary)
/// #         -> Result<PreparedStep, OperatorFault> {
/// #         self.0.prepare(p, n, shapes, kinds, words)
/// #     }
/// # }
/// # use ryo_operators::scalar_bindings::interface::ScalarBindingsServicePort;
/// # impl<K: ScalarBindingsServicePort> ScalarBindingsServicePort for MissingKernel<K> {
/// #     type Selection = K::Selection;
/// #     fn selected_functions(&self) -> &Self::Selection { self.0.selected_functions() }
/// # }
/// impl<S: ryo_table::worker_tables::interface::WorkerTablesServicePort, K: KernelPrepareServicePort + ScalarBindingsServicePort> KernelsServicePort<S> for MissingKernel<K> {}
/// ```
///
/// The selected execution must implement the operation on the scoped loan.
///
/// ```compile_fail,E0046
/// use ryo_operators::active_kernel::interface::ActiveKernelSessionServicePort;
/// struct MissingExecution;
/// impl<'a, S: ryo_table::worker_tables::interface::WorkerTablesServicePort + 'a> ActiveKernelSessionServicePort<'a, S> for MissingExecution {}
/// ```
///
/// The preparation port requires a recipe even for an operator that never sees input rows.
///
/// ```compile_fail,E0046
/// #[derive(Clone)]
/// struct MissingRecipe;
/// # impl ryo_operators::kernel_prepare::interface::OperatorShapeServicePort<ryo_operators::operator_catalog::types::OperatorCall> for MissingRecipe {
/// #     fn shape_of(&self, _: &ryo_operators::operator_catalog::types::OperatorCall, _: &[&ryo_table::table::schema::Shape]) -> Result<ryo_table::table::schema::Shape, ryo_operators::operator_catalog::errors::OperatorFault> { todo!() }
/// # }
/// impl ryo_operators::kernel_prepare::interface::KernelPrepareServicePort for MissingRecipe {}
/// ```
///
/// A stored row view must expose its cells. Reporting its dimensions alone leaves a method missing.
///
/// ```compile_fail,E0046
/// # use ryo_table::{table::{schema::ColumnNumber,types::{CellKind,Count,RowCount}},stored_read::interface::StoredReadServicePort as StoredRead};
/// struct Dimensions<R>(R);
/// impl<R: StoredRead> StoredRead for Dimensions<R> {
///     fn width(&self) -> Count { self.0.width() }
///     fn kind(&self, col: ColumnNumber) -> CellKind { self.0.kind(col) }
///     fn rows(&self) -> RowCount { self.0.rows() }
/// }
/// ```
///
/// Reading a borrowed cell cannot request an additional table store.
///
/// ```compile_fail,E0050
/// # use ryo_table::{table::{schema::ColumnNumber,types::{CellKind,CellWord,Count,RowCount,RowNumber}},stored_read::interface::StoredReadServicePort as StoredRead, worker_tables::interface::WorkerTablesServicePort as Tables};
/// struct Acquiring<R, S>(R, S);
/// impl<R: StoredRead, S: Tables> StoredRead for Acquiring<R, S> {
/// #   fn width(&self) -> Count { self.0.width() }
/// #   fn kind(&self, col: ColumnNumber) -> CellKind { self.0.kind(col) }
/// #   fn rows(&self) -> RowCount { self.0.rows() }
///     fn cell(&self, row: RowNumber, col: ColumnNumber, _store: &mut S) -> CellWord {
///         self.0.cell(row, col)
///     }
/// }
/// ```
///
/// The node view borrows its worker buffers. Returning the view requires an owner that still lives.
///
/// ```compile_fail,E0515
/// use ryo_operators::frame_owner::factory;
/// use ryo_operators::run::types::NodeRows;
/// use ryo_operators::steps::types::PlanNodeId;
/// use ryo_operators::worker_frame::interface::WorkerFrameServicePort as _;
/// fn detached<'a, S: ryo_table::worker_tables::interface::WorkerTablesServicePort + 'a>(store: S, node: PlanNodeId) -> NodeRows<S::Reader<'a>> {
///     let owner = factory::new(store, instrumentation::Off, ryo_operators::write_policy::factory::new);
///     owner.rows(node)
/// }
/// ```
pub trait OperatorsItem {
    /// The stable typed operator identity.
    const NAME: OperatorName;
    /// Read the identity through an opaque item returned by the member factory.
    fn name(&self) -> OperatorName;
    /// Which producer references the caller wrote, retaining order and repetitions.
    fn inputs(&self) -> StepInputs;
    /// Output schema for this call over these source schemas.
    ///
    /// # Errors
    /// Returns a fault if the sources do not match the operation's arguments.
    fn shape(&self, inputs: &[&Shape]) -> Result<Shape, OperatorFault>;
    /// Bind the kernel's reusable recipe against this plan's names.
    ///
    /// # Errors
    /// Returns a fault when the supplied schemas cannot produce the requested recipe.
    fn prepare(&self, inputs: &[&Shape]) -> Result<SelectedRecipe, OperatorFault>;
}

/// Bind one typed call without cloning the authored arguments.
macro_rules! item {
    ($owner:ident, $name:ident, $arguments:ident) => {
        item!(@impl $owner, $name, $arguments, |_, _| Ok(crate::kernels::concepts::recipe::types::BoundOperation::Read));
    };
    ($owner:ident, $name:ident, $arguments:ident, $bind:expr) => {
        item!(@impl $owner, $name, $arguments, $bind);
    };
    (@impl $owner:ident, $name:ident, $arguments:ident, $bind:expr) => {
        /// Operations on the arguments of this call.
        pub(super) struct $owner<'a>(pub(super) &'a $arguments);

        impl crate::operator_catalog::collections::operators::interface::OperatorsItem for $owner<'_> {
            const NAME: crate::operator_catalog::types::OperatorName = crate::operator_catalog::types::OperatorName::$name;
            fn name(&self) -> crate::operator_catalog::types::OperatorName {
                Self::NAME
            }
            fn inputs(&self) -> crate::operands::types::StepInputs {
                inputs(self.0)
            }
            fn shape(&self, inputs: &[&ryo_table::table::schema::Shape]) -> Result<ryo_table::table::schema::Shape, crate::operator_catalog::errors::OperatorFault> {
                shape(self.0, inputs)
            }
            fn prepare(
                &self,
                inputs: &[&ryo_table::table::schema::Shape],
            ) -> Result<
                crate::operator_catalog::concepts::operator_bindings::types::SelectedRecipe,
                crate::operator_catalog::errors::OperatorFault,
            > {
                ($bind)(self.0, inputs).map(|data| {
                    crate::operator_catalog::concepts::operator_bindings::types::SelectedRecipe::Ready(
                        crate::kernel_prepare::types::BuiltStep::from((self.name(), data)).0,
                    )
                })
            }
        }
    };
}

/// Each test chooses its own variant and factory independently of catalog dispatch.
#[cfg(test)]
macro_rules! operator_sample {
    ($variant:ident, $factory:path) => {
        |call| match call {
            crate::operator_catalog::types::OperatorCall::$variant(arguments) => {
                Some($factory(arguments))
            }
            _ => None,
        }
    };
}
