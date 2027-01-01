//! Boundary data types exchanged across `DslServicePort`.

use super::concepts::ir_call::types::RyoData;
use super::concepts::ir_ids::types::StarAttr;

/// One top-level native global binding exported by the query DSL.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct DslGlobalEntry {
    /// Global identifier name.
    pub(crate) name: StarAttr<'static>,
    /// Native DSL handle value.
    pub(crate) value: RyoData,
}

/// Complete catalog of top-level native query-DSL global bindings.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct DslGlobalCatalog(pub(crate) Vec<DslGlobalEntry>);

/// Closed outcome of looking up an attribute on a native DSL handle.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum DslAttrLookup {
    /// Attribute resolved to a new native DSL handle.
    Found(RyoData),
    /// Attribute does not exist on this handle.
    Missing,
}

/// Whether invoking a native DSL handle allocates a fresh `NodeVar`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DslVarNeed {
    /// Invocation allocates no anchor handle.
    Zero,
    /// Invocation allocates one fresh anchor handle.
    One,
}

/// Binary arithmetic operation evaluated on a native DSL handle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DslArithOp {
    /// `self + rhs`.
    Add,
    /// `lhs + self`.
    RAdd,
    /// `self - rhs`.
    Sub,
}

/// Closed outcome of evaluating binary arithmetic on a native DSL handle.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum DslArithOutcome {
    /// Handle supported arithmetic and produced a new scalar expression handle.
    Applied(RyoData),
    /// Handle is not a scalar arithmetic operand.
    NotScalar,
}

/// Estimated native Rust byte footprint of a newly constructed DSL handle.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct DslByteEstimate(pub(crate) usize);

/// Remaining native Rust byte budget passed into materializing DSL invocations.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct DslByteBudget(pub(crate) usize);
