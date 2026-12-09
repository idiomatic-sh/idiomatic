//! Static calls on each catalog item and its own typed arguments.
use crate::compare::concepts::binding::interface::ScalarCompare;
use crate::kernels::concepts::recipe::types::BoundOperation;
use crate::operator_catalog::concepts::arguments::types::StepInputs;
use crate::operator_catalog::concepts::name::types::OperatorName;
use crate::operator_catalog::errors::OperatorFault;
use ryo_symbols::Intern;
use ryo_table::Shape;

/// Row-free operations supplied by each private kernel item.
///
/// The public preparation and execution ports expose the same ownership boundaries that the item
/// implements inside the crate. A kernel must supply its execution step, including when it delegates
/// preparation to another kernel.
///
/// ```compile_fail,E0046
/// # use ryo_operators::{KernelPrepare, Kernels, OperatorFault, PlanNodeId, PreparedProgram, PreparedStep};
/// # #[derive(Clone)]
/// # struct MissingKernel<K>(K);
/// # impl<K: KernelPrepare> KernelPrepare for MissingKernel<K> {
/// #     fn prepare(&self, p: &PreparedProgram, n: PlanNodeId, shapes: &[&ryo_table::Shape],
/// #         kinds: &[ryo_table::CellWord], words: &mut impl ryo_symbols::Intern)
/// #         -> Result<PreparedStep, OperatorFault> {
/// #         self.0.prepare(p, n, shapes, kinds, words)
/// #     }
/// # }
/// impl<S: ryo_table::Tables, K: KernelPrepare> Kernels<S> for MissingKernel<K> {}
/// ```
///
/// The preparation port requires a recipe even for an operator that never sees input rows.
///
/// ```compile_fail,E0046
/// #[derive(Clone)]
/// struct MissingRecipe;
/// impl ryo_operators::KernelPrepare for MissingRecipe {}
/// ```
///
/// A stored row view must expose its cells. Reporting its dimensions alone leaves a method missing.
///
/// ```compile_fail,E0046
/// # use ryo_table::{CellKind, ColumnNumber, Count, RowCount, StoredRead};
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
/// # use ryo_table::{CellKind, CellWord, ColumnNumber, Count, RowCount, RowNumber, StoredRead, Tables};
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
/// use ryo_operators::{FileBuffers, NodeRows, PlanNodeId, run::service::rows};
/// fn detached<'a, S: ryo_table::Tables + 'a>(buffers: FileBuffers<S>, node: PlanNodeId) -> NodeRows<'a, S> {
///     rows(&buffers, node)
/// }
/// ```
pub(crate) trait OperatorsItem {
    /// The matching variant's parameters.
    type Arguments;
    /// The stable typed operator identity.
    const NAME: OperatorName;
    /// Which producer references the caller wrote, retaining order and repetitions.
    fn inputs(arguments: &Self::Arguments) -> StepInputs;
    /// Output schema for this call over these source schemas.
    fn shape(arguments: &Self::Arguments, inputs: &[&Shape]) -> Result<Shape, OperatorFault>;
    /// Bind the kernel's reusable recipe against this plan's names and dictionary.
    fn prepare<C>(
        arguments: &Self::Arguments,
        inputs: &[&Shape],
        compare: &C,
        symbols: &mut impl Intern,
    ) -> Result<BoundOperation, OperatorFault>
    where
        C: ScalarCompare;
}

/// Connect a typed operation to its local implementations. A row-only operation has no recipe.
macro_rules! item {
    ($name:ident,$arguments:ident) => { item!(@impl $name, $arguments, |_,_,_,_| Ok(crate::kernels::concepts::recipe::types::BoundOperation::Read)); };
    ($name:ident,$arguments:ident,$bind:expr) => { item!(@impl $name, $arguments, $bind); };
    (@impl $name:ident,$arguments:ident,$bind:expr) => {
        /// Static operations associated with this operator's typed calls.
        pub(crate) struct $name;
        impl crate::operator_catalog::collections::operators::interface::OperatorsItem for $name {
            type Arguments=$arguments;
            const NAME:crate::operator_catalog::concepts::name::types::OperatorName=crate::operator_catalog::concepts::name::types::OperatorName::$name;
            fn inputs(arguments:&Self::Arguments)->crate::operator_catalog::concepts::arguments::types::StepInputs { inputs(arguments) }
            fn shape(arguments:&Self::Arguments,inputs:&[&ryo_table::Shape])->Result<ryo_table::Shape,crate::operator_catalog::errors::OperatorFault>{shape(arguments,inputs)}
            fn prepare<C>(arguments:&Self::Arguments,inputs:&[&ryo_table::Shape],compare:&C,symbols:&mut impl ryo_symbols::Intern)->Result<crate::kernels::concepts::recipe::types::BoundOperation,crate::operator_catalog::errors::OperatorFault> where C: crate::compare::concepts::binding::interface::ScalarCompare{($bind)(arguments,inputs,compare,symbols)}
        }
    };
}
