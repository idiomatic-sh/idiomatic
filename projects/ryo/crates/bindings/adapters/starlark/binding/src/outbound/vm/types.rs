//! Plain batch evaluation data exchanged across `VmOutboundPort`.

use ryo::query::select::Query;
use ryo_bindings::binding::errors::BindingError;
use ryo_bindings::binding::types::Request;

/// Zero-based entry index passed into and returned from [`super::interface::VmOutboundPort`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct VmSlot(pub(crate) usize);

/// Bounded worker count requested for batch VM evaluation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct VmWorkerCount(pub(crate) usize);

/// Borrowed attribute or global symbol identifier crossed between VM adapter and pure DSL.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct VmAttrName<'a>(pub(crate) &'a str);

/// Borrowed UTF-8 text unpacked from a VM argument (zero-copy from the VM heap).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct VmText<'a>(pub(crate) &'a str);

/// Signed 64-bit integer unpacked from a VM argument.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct VmInt(pub(crate) i64);

/// Estimated native Rust byte footprint reported by handle estimation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct VmByteEstimate(pub(crate) usize);

/// Index into a flattened [`VmCallInput::arena`] slice.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct VmArgIdx(pub(crate) usize);

/// One named keyword argument unpacked from a VM invocation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct VmNamedArg<'a> {
    /// Keyword identifier.
    pub(crate) key: VmText<'a>,
    /// Index of unpacked argument value inside [`VmCallInput::arena`].
    pub(crate) arg: VmArgIdx,
}

/// One string-keyed entry unpacked from a VM dictionary argument.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct VmDictEntry<'a> {
    /// UTF-8 dictionary key.
    pub(crate) key: VmText<'a>,
    /// Index of unpacked entry value inside [`VmCallInput::arena`].
    pub(crate) entry_val: VmArgIdx,
}

/// Non-recursive unpacked VM argument node generic over borrowed host handle `H`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum VmArgNode<'a, H> {
    /// VM null / `None`.
    None,
    /// VM boolean `True`.
    BoolTrue,
    /// VM boolean `False`.
    BoolFalse,
    /// VM signed 64-bit integer.
    Int(VmInt),
    /// VM UTF-8 string borrowed directly from the active VM heap.
    Text(VmText<'a>),
    /// VM list of child node indices.
    List(Vec<VmArgIdx>),
    /// VM tuple of child node indices.
    Tuple(Vec<VmArgIdx>),
    /// VM string-keyed dictionary entries.
    Dict(Vec<VmDictEntry<'a>>),
    /// Borrowed native host handle from the active VM heap.
    Handle(&'a H),
}

/// Complete unpacked positional and keyword arguments of one VM invocation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct VmCallInput<'a, H> {
    /// Flat arena of unpacked argument nodes.
    pub(crate) arena: Vec<VmArgNode<'a, H>>,
    /// Positional argument root indices.
    pub(crate) positional: Vec<VmArgIdx>,
    /// Keyword argument entries.
    pub(crate) keywords: Vec<VmNamedArg<'a>>,
}

/// One top-level global symbol binding registered into the VM environment.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct VmGlobalEntry<H> {
    /// Global identifier name.
    pub(crate) name: VmAttrName<'static>,
    /// Bound native handle value.
    pub(crate) handle: H,
}

/// Closed outcome of looking up an attribute on a native host handle.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum VmAttrLookup<H> {
    /// Attribute resolved to a new native host handle.
    Found(H),
    /// Attribute does not exist on this handle.
    Missing,
}

/// Whether invoking a native host handle allocates a fresh `NodeVar`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum VmVarNeed {
    /// Invocation allocates no anchor handle.
    Zero,
    /// Invocation allocates one fresh anchor handle.
    One,
}

/// Static display label, variable allocation need, and native byte estimate for one host handle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct VmHandleMeta {
    /// Static display label printed for the handle.
    pub(crate) display_label: VmAttrName<'static>,
    /// Whether invoking this handle allocates a fresh `NodeVar`.
    pub(crate) var_need: VmVarNeed,
    /// Estimated native Rust byte footprint of the handle.
    pub(crate) bytes: VmByteEstimate,
}

/// Binary arithmetic operation forwarded to host scalar arithmetic.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum VmArithOp {
    /// `self + rhs`.
    Add,
    /// `lhs + self`.
    RAdd,
    /// `self - rhs`.
    Sub,
}

/// Closed outcome of evaluating binary arithmetic on a host handle.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum VmArithOutcome<H> {
    /// Handle supported arithmetic and produced a new handle.
    Applied(H),
    /// Handle is not a scalar arithmetic operand.
    NotScalar,
}

/// Fault message returned by host handle bridge callbacks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct VmBridgeError(pub(crate) Box<str>);

/// Borrowed batch input evaluated by [`super::interface::VmOutboundPort::evaluate_batch`].
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct VmBatchRequest<'a> {
    /// Validated host binding load request containing libraries and rule entries.
    pub(crate) request: &'a Request,
    /// Ordered entry slots to evaluate.
    pub(crate) work_order: &'a [VmSlot],
    /// Bounded parallel worker count.
    pub(crate) worker_count: VmWorkerCount,
}

/// Evaluation outcome for one entry slot returned by [`super::interface::VmOutboundPort::evaluate_batch`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct VmEvalOutcome {
    /// Original zero-based entry slot.
    pub(crate) slot: VmSlot,
    /// Lowered query or evaluation fault for `slot`.
    pub(crate) outcome: Result<Query, BindingError>,
}

/// Complete batch of per-slot VM evaluation outcomes returned by [`super::interface::VmOutboundPort::evaluate_batch`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct VmBatchOutcomes(pub(crate) Vec<VmEvalOutcome>);
