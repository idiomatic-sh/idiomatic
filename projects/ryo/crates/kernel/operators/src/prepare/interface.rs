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
/// use ryo_operators::{operator_catalog::concepts::operator_bindings::interface::OperatorBindingsServicePort, operator_catalog::types::OperatorCall};
/// fn unbound<B: OperatorBindingsServicePort>(call: &OperatorCall) {
///     let _ = <B as OperatorBindingsServicePort>::shape_of(call, &[]);
/// }
/// ```
///
/// Preparation gets its shape resolver from the kernel. The relation catalog supplies scope only. A second operator collection is not accepted.
///
/// ```compile_fail,E0061
/// use instrumentation::Off;
/// use ryo_operators::kernel_prepare::interface::KernelPrepareServicePort;
/// use ryo_operators::operator_catalog::concepts::operator_bindings;
/// use ryo_relations::catalog::interface::CatalogServicePort;
/// fn mismatched<K: KernelPrepareServicePort>(kernel: K, catalog: impl CatalogServicePort + Sync, prefixes: impl ryo_operators::prepare::concepts::prefix_compilation::interface::PrefixCompilationServicePort + Sync) {
///     let history = ryo_symbols::history::factory::new(Off);
///     let lookup = ryo_symbols::lookup::factory::new(Off, history);
///     let _ = ryo_operators::prepare::factory::new(
///         ryo_operators::prepare::concepts::graph_binding::factory::new(kernel,
///             ryo_operators::prepare::concepts::demands::factory::new(ryo_symbols::factory::new(Off, lookup),Off),catalog,Off),
///         ryo_operators::prepare::concepts::stop_meta::factory::new(Off),
///         ryo_operators::prepare::concepts::subgraph::factory::new(Off),
///         prefixes, Off, operator_bindings::factory::new(Off));
/// }
/// ```
///
/// ```compile_fail,E0603
/// use ryo_operators::operator_catalog::collections::operators::closure::item::ClosureItem;
/// ```
///
/// ```compile_fail,E0603
/// use ryo_operators::kernels::concepts::recipe::types::BoundOperation;
/// ```
///
/// ```compile_fail,E0046
/// struct MissingPreparation;
/// impl ryo_operators::prepare::interface::PrepareServicePort for MissingPreparation {}
/// ```
pub trait PrepareServicePort: Sync {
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
