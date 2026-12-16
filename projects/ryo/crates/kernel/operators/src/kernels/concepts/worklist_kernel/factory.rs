//! Select all three worklist policies before opening the physical scan.
use super::interface::WorklistKernelServicePort;
use super::service::WorklistKernelService;
use crate::operator_catalog::concepts::worklist_columns::interface::WorklistColumnsServicePort;
use crate::operator_catalog::concepts::worklist_lattice::interface::WorklistLatticeServicePort;
use crate::operator_catalog::concepts::worklist_traversal::interface::WorklistTraversalServicePort;
use instrumentation::Instruments;

/// Keep field binding, state joins and frontier scheduling independently replaceable.
pub fn new<I, B, L, F>(
    kit: I,
    columns: B,
    lattice: L,
    traversal: F,
) -> impl WorklistKernelServicePort
where
    I: Instruments,
    B: WorklistColumnsServicePort,
    L: WorklistLatticeServicePort,
    F: WorklistTraversalServicePort,
{
    WorklistKernelService::new(kit, columns, lattice, traversal)
}
