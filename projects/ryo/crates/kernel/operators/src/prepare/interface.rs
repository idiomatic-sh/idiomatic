//! Bind a logical graph for its language and worker.
use crate::operator_catalog::errors::OperatorFault;
use crate::prepare::types::{LogicalProgram, PreparedProgram};
use ryo_symbols::intern::types::Dictionary;
use ryo_table::table::types::CellWord;
/// Compiles a rule’s dependency graph and determines the inputs its consumers need.
///
/// The catalog and evaluator own the concrete kernel operations. Implementors provide the public call.
///
/// Shape derivation requires the selected operator bindings.
///
/// ```compile_fail,E0061
/// use ryo_operators::{OperatorBindings, OperatorCall, OperatorItems};
/// fn unbound(call: &OperatorCall) {
///     let _ = <OperatorItems as OperatorBindings<OperatorCall>>::shape_of(call, &[]);
/// }
/// ```
///
/// Preparation takes its shape resolver from the kernel. There is no separate catalog argument.
///
/// ```compile_fail,E0061
/// use instrumentation::Off;
/// use ryo_operators::{KernelPrepareServicePort, OperatorItems, PrepareService};
/// fn mismatched<K: KernelPrepareServicePort>(kernel: K) {
///     let _ = PrepareService::<K, Off, _>::new(OperatorItems::all(), kernel, ryo_symbols::factory::new(Off), Off);
/// }
/// ```
///
/// ```compile_fail,E0603
/// use ryo_operators::operator_catalog::collections::operators::closure;
/// ```
///
/// ```compile_fail,E0603
/// use ryo_operators::kernels::concepts::recipe::types::BoundOperation;
/// ```
///
/// ```compile_fail,E0046
/// struct MissingPreparation;
/// impl ryo_operators::Prepare for MissingPreparation {}
/// ```
pub trait Prepare: Sync {
    /// Resolve input shapes, demand and static predicates for the whole logical graph.
    ///
    /// # Errors
    /// Returns the preparation fault if a node refers forward or an emitted node is outside the plan.
    fn prepare(
        &self,
        program: &LogicalProgram<'_>,
        kind_words: &[CellWord],
        symbols: &mut Dictionary,
    ) -> Result<PreparedProgram, OperatorFault>;
}
