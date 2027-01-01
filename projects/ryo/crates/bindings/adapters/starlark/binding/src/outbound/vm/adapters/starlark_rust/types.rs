//! Passive data types internal to the Starlark-Rust VM adapter.

use crate::outbound::vm::types::{
    VmArgIdx, VmArgNode, VmArithOp, VmArithOutcome, VmAttrLookup, VmAttrName, VmBridgeError,
    VmByteEstimate, VmCallInput, VmHandleMeta, VmText,
};
use core::fmt::{Debug, Formatter, Result as FmtResult};
use core::sync::atomic::AtomicUsize;
use ryo::query::select::{NodeVar, Query};
use ryo_bindings::binding::types::{ParamKey, ParamValue, ScriptFile};
use starlark::Result as StarlarkResult;
use starlark::environment::Globals;
use starlark::syntax::AstModule;
use starlark::values::Value;
use std::sync::{Arc, Mutex};
use std::thread::ThreadId;

/// Function-pointer signature for host binary scalar arithmetic (`+` / `-`) with remaining byte cap.
pub(super) type EvalArithPtr<H> = fn(
    VmArithOp,
    &H,
    &VmCallInput<'_, H>,
    VmByteEstimate,
) -> Result<VmArithOutcome<H>, VmBridgeError>;

/// Function-pointer signature for host value invocation with remaining native byte budget and instruments.
pub(super) type InvokePtr<H, I> =
    fn(&H, &VmCallInput<'_, H>, NodeVar, VmByteEstimate, &I) -> Result<H, VmBridgeError>;

/// Closed outcome of charging an attribute lookup against the active module's unified budget.
pub(super) enum AttrBudgetCheck {
    /// Lookup stayed within `MAX_NATIVE_ALLOC_BYTES`, carrying the active budget slot.
    Allowed(VmBudgetSlot),
    /// Lookup crossed `MAX_NATIVE_ALLOC_BYTES` and must abort immediately.
    Exceeded,
}

/// Closed lookup outcome resolving a thread's active [`VmModuleBudget`] from a [`VmBudgetSlot`].
pub(super) enum VmBudgetLookup {
    /// Active evaluating module budget and its parent registry.
    Found(VmResolvedBudget),
    /// No module evaluation is currently active on this thread.
    Missing,
}

/// Unified cumulative native allocation ledger owned by one evaluating Starlark module.
#[derive(Debug)]
pub(super) struct VmModuleBudget {
    /// Cumulative native Rust bytes charged during this module's evaluation.
    pub(super) native_bytes: AtomicUsize,
    /// Starlark heap bytes already occupied by host-injected parameters before evaluation begins.
    pub(super) baseline_heap: VmNativeBytes,
}

/// Closed outcome of evaluating one binary arithmetic op (`+` / `-`) in `VmStarlarkRustAdapter`.
pub(super) enum VmBinaryArithResult<'v> {
    /// Handle supported scalar arithmetic and produced a Starlark result.
    Applied(StarlarkResult<Value<'v>>),
    /// Handle is not a scalar expression or property reference.
    NotScalar,
}

/// One active thread-to-module budget registration inside [`VmLedgerRegistry`].
#[derive(Debug)]
pub(super) struct VmActiveLedgerEntry {
    /// Worker thread currently executing `eval_module`.
    pub(super) thread: ThreadId,
    /// Unified cumulative native + heap budget for that module.
    pub(super) budget: Arc<VmModuleBudget>,
}

/// Instance-owned per-thread active-budget registry enabling frozen/global values to charge the evaluating module cleanly.
#[derive(Debug)]
pub(super) struct VmLedgerRegistry {
    /// Stack of active thread-to-budget entries for modules currently evaluating on worker threads.
    pub(super) active: Mutex<Vec<VmActiveLedgerEntry>>,
}

/// RAII registration guard binding one thread's active [`VmModuleBudget`] for the duration of `eval_module`.
pub(super) struct VmLedgerGuard<'a> {
    /// Owning instance registry.
    pub(super) registry: &'a VmLedgerRegistry,
    /// Thread id registered on entry and removed on drop.
    pub(super) thread: ThreadId,
}

/// Resolved active module budget paired with its owning instance registry.
pub(super) struct VmResolvedBudget {
    /// Active module's unified native + heap budget ledger.
    pub(super) budget: Arc<VmModuleBudget>,
    /// Owning instance registry preserved for future freezing.
    pub(super) ledger: Arc<VmLedgerRegistry>,
}

/// Closed outcome of attempting to unpack a flat scalar Starlark `Value`.
#[derive(Clone, Copy)]
pub(super) enum ScalarUnpack {
    /// Value unpacked directly into `VmUnpackBuf::nodes` at `VmArgIdx`.
    Scalar(VmArgIdx),
    /// Value is a container or unsupported type requiring container traversal.
    Container,
}

/// Nominal function-pointer wrapper for host binary scalar arithmetic (`+` / `-`).
pub(super) struct EvalArithFn<H: 'static>(pub(super) EvalArithPtr<H>);

impl<H: 'static> Clone for EvalArithFn<H> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<H: 'static> Copy for EvalArithFn<H> {}

impl<H: 'static> Debug for EvalArithFn<H> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(core::any::type_name::<Self>()).finish()
    }
}

/// Nominal function-pointer wrapper extracting an `Arc`-shared canonical [`Query`] from a host handle.
pub(super) struct ExtractQueryFn<H: 'static>(
    pub(super) fn(&H) -> Result<Arc<Query>, VmBridgeError>,
);

impl<H: 'static> Clone for ExtractQueryFn<H> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<H: 'static> Copy for ExtractQueryFn<H> {}

impl<H: 'static> Debug for ExtractQueryFn<H> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(core::any::type_name::<Self>()).finish()
    }
}

/// Private `Copy` dispatch table carried inside bound Starlark values.
pub(super) struct VmDispatch<H: 'static, I: 'static> {
    /// Return display label, variable allocation need, and byte estimate for a handle.
    pub(super) handle_meta: fn(&H) -> VmHandleMeta,
    /// Resolve attribute access on a handle.
    pub(super) resolve_attr: fn(&H, VmAttrName<'_>) -> VmAttrLookup<H>,
    /// Execute one native handle call with unpacked input, optional `new_var`, remaining byte cap, and instruments.
    pub(super) invoke: InvokePtr<H, I>,
    /// Evaluate binary arithmetic (`+` / `-`) against a handle and single-node unpacked operand.
    pub(super) eval_arith: EvalArithFn<H>,
}

impl<H: 'static, I: 'static> Clone for VmDispatch<H, I> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<H: 'static, I: 'static> Copy for VmDispatch<H, I> {}

impl<H: 'static, I: 'static> Debug for VmDispatch<H, I> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(core::any::type_name::<Self>()).finish()
    }
}

/// Boxed runtime coordinator state kept out-of-line so Starlark heap values remain compact.
pub(super) struct VmRuntimeState<H: 'static, I: 'static> {
    /// Immutable Starlark `Globals` constructed once at wiring time.
    pub(super) globals: Globals,
    /// Pure query extractor bound at construction.
    pub(super) extract_query: ExtractQueryFn<H>,
    /// Shared measurement kit bound at construction for entry and argument preflight spans.
    pub(super) instruments: Arc<I>,
    /// Instance-owned active-module ledger registry shared by globals and frozen values.
    pub(super) ledger: Arc<VmLedgerRegistry>,
}

/// Per-module unified native allocation budget slot carried on Starlark heap values.
#[derive(Clone, Debug)]
pub(super) enum VmBudgetSlot {
    /// Immutable global or frozen library value resolving the current thread's evaluating module via `VmLedgerRegistry`.
    Ledger(Arc<VmLedgerRegistry>),
    /// Active module value directly referencing its evaluating module's unified [`VmModuleBudget`].
    Active {
        /// Unified cumulative native + heap budget for the active module.
        budget: Arc<VmModuleBudget>,
        /// Owning instance registry retained so `try_freeze_directly` drops `budget` cleanly.
        ledger: Arc<VmLedgerRegistry>,
    },
}

/// Explicit state of `VmStarlarkRustAdapter`: runtime coordinator vs bound Starlark heap value.
pub(super) enum VmAdapterState<H: 'static, I: 'static> {
    /// Active adapter runtime holding frozen immutable `Globals`, query extractor, and instruments.
    Runtime(Box<VmRuntimeState<H, I>>),
    /// Bound host handle living on a Starlark heap with its `Copy` dispatch table.
    Value {
        /// Opaque host handle carried across Starlark expressions.
        handle: H,
        /// Pure function-pointer dispatch table (`Copy`, zero ref-counting).
        ops: VmDispatch<H, I>,
        /// Per-module cumulative native byte budget slot (`Global` for static globals).
        budget: VmBudgetSlot,
    },
}

impl<H: Debug + 'static, I: 'static> Debug for VmAdapterState<H, I> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        match self {
            Self::Runtime(_) => f.debug_struct(core::any::type_name::<Self>()).finish(),
            Self::Value { handle, .. } => f
                .debug_tuple(core::any::type_name::<Self>())
                .field(handle)
                .finish(),
        }
    }
}

/// Lock-free per-module evaluation counters attached to `Evaluator::extra`.
#[derive(starlark::any::ProvidesStaticType)]
pub(super) struct VmEvalContext<I: 'static> {
    /// Zero for entry modules, one-based topological ordinal for libraries.
    pub(super) module_tag: VmModuleTag,
    /// One-based monotonically increasing sequence counter (`0` is reserved for `NodeVar::root()`).
    pub(super) next_seq: AtomicUsize,
    /// Unified cumulative native + heap budget ledger for this module evaluation.
    pub(super) budget: Arc<VmModuleBudget>,
    /// Owning instance ledger registry retained for newly created active values.
    pub(super) ledger: Arc<VmLedgerRegistry>,
    /// Shared measurement kit for zero-overhead invocation spans.
    pub(super) instruments: Arc<I>,
}

/// Zero-based module ordinal (0 for entry module, 1.. for imported libraries).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) struct VmModuleTag(pub(super) usize);

/// Cumulative node or visit budget counter enforced inside the Starlark adapter.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) struct VmTickCount(pub(super) usize);

/// Nesting depth counter tracked during recursive parameter injection and argument unpacking.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) struct VmDepth(pub(super) usize);

/// Native Rust byte count charged against the per-module native allocation budget.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) struct VmNativeBytes(pub(super) usize);

/// Element count carried by iterative container unpacking or parameter allocation frames.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct VmContainerLen(pub(super) usize);

/// Zero-based index identifying one parsed library module during topological ordering.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) struct VmLibIndex(pub(super) usize);

/// Parsed Starlark library module paired with its resolved library dependency indices.
pub(super) struct VmParsedLibrary {
    /// Logical repository-relative module path.
    pub(super) path: ScriptFile,
    /// Parsed and lint-clean Starlark AST ready for evaluation.
    pub(super) ast: AstModule,
    /// Indices of library modules loaded by this library.
    pub(super) deps: Vec<VmLibIndex>,
}

/// Topologically ordered Starlark library evaluation plan.
pub(super) struct VmPlannedLibraries {
    /// Parsed library modules indexed by `VmLibIndex`.
    pub(super) parsed: Vec<VmParsedLibrary>,
    /// Topological evaluation order (dependencies before dependents).
    pub(super) order: Vec<VmLibIndex>,
}

/// Explicit slot state holding a parsed library until topological evaluation consumes it.
pub(super) enum VmPlannedSlot {
    /// Library has not yet been evaluated.
    Ready(Box<VmParsedLibrary>),
    /// Library has already been moved into evaluation.
    Taken,
}

/// Three-state visit marker for iterative cycle-detecting topological sort of Starlark libraries.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum LibraryVisitState {
    /// Library has not yet been entered.
    Unvisited,
    /// Library is currently on the active DFS path.
    Visiting,
    /// Library and all of its transitive imports have been ordered.
    Visited,
}

/// Explicit DFS stack frame for iterative topological ordering.
pub(super) enum VmDfsFrame {
    /// Enter library and schedule its dependencies.
    Enter(VmLibIndex),
    /// Mark library complete and append it to topological output.
    Exit(VmLibIndex),
}

/// Explicit iterative worklist item converting a recursive [`ParamValue`] onto a Starlark `Heap`.
pub(super) enum VmParamStep<'a> {
    /// Inspect one `ParamValue` at nesting depth `VmDepth`.
    Visit(&'a ParamValue, VmDepth),
    /// Pop `count` allocated Starlark values into a Starlark `list`.
    BuildList(VmContainerLen),
    /// Pop allocated Starlark values paired with `keys` into a Starlark `dict`.
    BuildMap(Vec<&'a ParamKey>),
}

/// Iterative work item for unpacking arbitrary nested Starlark values into a flat `Vec<VmArgNode>`.
#[derive(Clone, Copy)]
pub(super) enum VmUnpackStep<'v> {
    /// Inspect one Starlark `Value` at nesting depth `VmDepth`.
    Visit(Value<'v>, VmDepth),
    /// Pop `len` child `VmArgIdx` values into `VmArgNode::List`.
    BuildList(VmContainerLen),
    /// Pop `len` child `VmArgIdx` values into `VmArgNode::Tuple`.
    BuildTuple(VmContainerLen),
    /// Pop `len` entries from `dict_keys` and `out` into `VmArgNode::Dict`.
    BuildDict(VmContainerLen),
}

/// Unpacked Starlark call arguments paired with the native bytes allocated while unpacking.
pub(super) struct VmUnpackedCall<'v, H> {
    /// Flat unpacked positional and keyword arguments.
    pub(super) input: VmCallInput<'v, H>,
    /// Native Rust bytes consumed while unpacking `input`.
    pub(super) bytes: VmNativeBytes,
}

/// Unpack scratch buffers reused while converting a Starlark argument list into `VmCallInput`.
pub(super) struct VmUnpackBuf<'v, H> {
    /// Flat node arena.
    pub(super) nodes: Vec<VmArgNode<'v, H>>,
    /// Worklist stack.
    pub(super) work: Vec<VmUnpackStep<'v>>,
    /// Value index output stack.
    pub(super) out: Vec<VmArgIdx>,
    /// Reusable LIFO key scratch stack for nested dict unpacking.
    pub(super) dict_keys: Vec<VmText<'v>>,
    /// Reusable LIFO value scratch buffer for nested dict unpacking.
    pub(super) dict_vals: Vec<Value<'v>>,
    /// Total visited user argument values.
    pub(super) visited: VmTickCount,
    /// Number of pending `VmUnpackStep::Visit` items currently queued in `work` (excludes build markers).
    pub(super) queued_visits: VmTickCount,
    /// Native Rust bytes charged so far.
    pub(super) bytes: VmNativeBytes,
    /// Remaining native Rust byte cap.
    pub(super) max_bytes: VmNativeBytes,
}
