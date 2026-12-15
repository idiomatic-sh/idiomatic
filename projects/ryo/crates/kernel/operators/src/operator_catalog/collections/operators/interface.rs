//! Calls on each catalog item and its own typed arguments.
use crate::kernels::concepts::recipe::types::PreparedStep;
use crate::operands::types::StepInputs;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::{OperatorName, SelectedRecipe};
use ryo_symbols::intern::types::Dictionary;
use ryo_table::table::schema::Shape;

/// Row-free operations supplied by each private kernel item.
///
/// The public preparation and execution ports expose the same ownership boundaries that the item
/// implements inside the crate. A kernel must supply its execution step, including when it delegates
/// preparation to another kernel.
///
/// ```compile_fail,E0277
/// # use ryo_operators::kernel_prepare::interface::KernelPrepareServicePort;
/// # use ryo_operators::kernels::interface::KernelsServicePort;
/// # use ryo_operators::{operator_catalog::errors::OperatorFault, steps::types::PlanNodeId, prepare::types::PreparedProgram, kernels::types::PreparedStep};
/// # #[derive(Clone)]
/// # struct MissingKernel<K>(K);
/// # impl<K: KernelPrepareServicePort> ryo_operators::operator_catalog::collections::operators::interface::OperatorShape<ryo_operators::operator_catalog::types::OperatorCall> for MissingKernel<K> {
/// #     fn shape_of(&self, call: &ryo_operators::operator_catalog::types::OperatorCall, shapes: &[&ryo_table::table::schema::Shape]) -> Result<ryo_table::table::schema::Shape, OperatorFault> { self.0.shape_of(call,shapes) }
/// # }
/// # impl<K: KernelPrepareServicePort> KernelPrepareServicePort for MissingKernel<K> {
/// #     fn prepare(&self, p: &PreparedProgram, n: PlanNodeId, shapes: &[&ryo_table::table::schema::Shape],
/// #         kinds: &[ryo_table::table::types::CellWord], words: &mut ryo_symbols::intern::types::Dictionary)
/// #         -> Result<PreparedStep, OperatorFault> {
/// #         self.0.prepare(p, n, shapes, kinds, words)
/// #     }
/// # }
/// impl<S: ryo_table::worker_tables::interface::WorkerTablesServicePort, K: KernelPrepareServicePort> KernelsServicePort<S> for MissingKernel<K> {}
/// ```
///
/// An active kernel factory must actually bind a scoped execution.
///
/// ```compile_fail,E0046
/// use ryo_operators::kernels::concepts::active_kernel::interface::ActiveKernelFactory;
/// struct MissingExecution;
/// impl<S: ryo_table::worker_tables::interface::WorkerTablesServicePort> ActiveKernelFactory<S> for MissingExecution {}
/// ```
///
/// The preparation port requires a recipe even for an operator that never sees input rows.
///
/// ```compile_fail,E0046
/// #[derive(Clone)]
/// struct MissingRecipe;
/// # impl ryo_operators::operator_catalog::collections::operators::interface::OperatorShape<ryo_operators::operator_catalog::types::OperatorCall> for MissingRecipe {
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
/// use ryo_operators::run::types::FileBuffers;
/// use ryo_operators::run::types::NodeRows;
/// use ryo_operators::steps::types::PlanNodeId;
/// use ryo_operators::worker_frame::interface::WorkerFrameServicePort as _;
/// fn detached<'a, S: ryo_table::worker_tables::interface::WorkerTablesServicePort + 'a>(buffers: FileBuffers<S>, node: PlanNodeId) -> NodeRows<'a, S> {
///     buffers.rows(node)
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
                    ) -> Result<crate::operator_catalog::types::SelectedRecipe, crate::operator_catalog::errors::OperatorFault> {
                ($bind)(self.0, inputs).map(|data| crate::operator_catalog::types::SelectedRecipe::Ready(crate::kernels::concepts::select::service::wrap_step(self.name(), data)))
            }
        }
    };
}

/// Supply the bindings chosen for schema lookup to the kernel using that catalog.
pub trait OperatorSelection {
    /// The catalog's configured collection.
    type Items;
    /// Borrow the selected operators without performing an observed lookup.
    fn selected_operators(&self) -> &Self::Items;
}

/// Closed collection shared by catalog lookup, logical binding and kernel preparation.
/// Clones supplied to a catalog and kernel must preserve configured behavior. Authored
/// operator names and observation identities remain those of the query vocabulary.
pub trait OperatorBindings<Call> {
    /// Resolve the producers in authored order.
    fn sources(&self, call: &Call) -> StepInputs;
    /// Derive the result shape without entering a second observation window.
    ///
    /// # Errors
    /// Rejects incompatible source schemas or operator arguments.
    fn shape_of(&self, call: &Call, inputs: &[&Shape]) -> Result<Shape, OperatorFault>;
    /// Bind a non-select operation to the prepared input schema.
    ///
    /// # Errors
    /// Returns the selected operator’s preparation fault.
    fn bind_item(&self, call: &Call, inputs: &[&Shape]) -> Result<SelectedRecipe, OperatorFault>;
}

/// Resolve an operator schema while preparing a logical graph.
pub trait OperatorShape<Call> {
    /// Compute the output shape of the supplied call.
    ///
    /// # Errors
    /// Returns the shape fault from the selected kernel.
    fn shape_of(&self, call: &Call, inputs: &[&Shape]) -> Result<Shape, OperatorFault>;
}

/// Bind a typed operator through the collection chosen by the worker.
pub(crate) trait OperatorRecipeServicePort<Call> {
    /// Materialize the selected item's exact output with this worker's dictionary.
    fn bind_selected(
        &self,
        selection: SelectedRecipe,
        symbols: &mut Dictionary,
    ) -> Result<PreparedStep, OperatorFault>;

    /// Compile the recipe for an ordinary catalog call.
    fn bind_item(
        &self,
        call: &Call,
        inputs: &[&Shape],
        symbols: &mut Dictionary,
    ) -> Result<PreparedStep, OperatorFault>;
}
