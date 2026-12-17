//! Inputs for static decisions about bound graphs and their row predicates.
use crate::kernel_prepare::interface::KernelPrepareServicePort;
use crate::kernel_prepare::types::CompileScopeId;
use crate::operator_catalog::collections::operators::select::types::Selection;
use crate::prepare::concepts::prefix::types::{PrefixDispatchOffset, PrefixMatcherId};
use crate::prepare::types::{BoundNode, PreparedProgram, StopFlags};
use crate::steps::types::{PlanNodeId, SourceOrdinal};
use ryo_table::table::schema::ColumnNumber;

/// Flags declared by a node and the mask requested by a stop probe.
pub(crate) struct StopMask(pub StopFlags, pub StopFlags);

/// The node whose producer must be checked before opening a kernel.
pub(crate) struct FrameGate<'a>(pub &'a PreparedProgram, pub &'a BoundNode);

/// A selected source column that may have a matching key on the other input.
pub(crate) struct EquijoinKey<'a>(pub &'a Selection, pub SourceOrdinal, pub ColumnNumber);

/// Root node and key column for a candidate closed partition.
pub(crate) struct PartitionRoot<'a>(pub &'a PreparedProgram, pub PlanNodeId, pub ColumnNumber);

/// A bad pattern can first be discovered while reading a row.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum PatternBinding {
    /// Static text is compiled during preparation.
    Literal,
    /// A row supplies the text to be compiled.
    PerRow,
}

/// Releases the active compile scope immediately if `PrepareService::bind_steps` unwinds.
pub(super) struct CompileScopeGuard<'a, K: KernelPrepareServicePort> {
    /// Kernel preparation collaborator owning the active compile cache.
    pub(super) kernels: &'a K,
    /// Active scope identifier waiting to be released unless disarmed on normal/error exit.
    pub(super) scope: Option<CompileScopeId>,
}

/// Reusable CSR storage for the single-node matchers indexed by grammar kind.
#[derive(Default)]
pub(crate) struct KindDispatch {
    /// Start and end of each grammar kind's bucket.
    pub offsets: Vec<PrefixDispatchOffset>,
    /// Matcher ordinals in bucket order.
    pub entries: Vec<PrefixMatcherId>,
}
