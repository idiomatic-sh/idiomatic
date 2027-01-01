//! VM execution caps, argument unpack budgets, and static diagnostic strings.

/// Global variable name injected into entry modules carrying typed host parameters.
pub(crate) const PARAMS_GLOBAL: &str = "params";
/// Top-level export read from every evaluated Starlark entry module.
pub(crate) const EXPORT_QUERY: &str = "QUERY";

/// Maximum Starlark VM ticks (calls + loop backedges) allowed during evaluation of one module.
pub(crate) const MAX_EVAL_TICKS: u64 = 500_000_u64;
/// Maximum Starlark heap allocation in bytes allowed during evaluation of one module (64 MiB).
pub(crate) const MAX_EVAL_HEAP_BYTES: usize = 64_usize * 1024_usize * 1024_usize;
/// Maximum Starlark call-stack depth allowed during evaluation of one module.
pub(crate) const MAX_EVAL_CALLSTACK: usize = 64_usize;
/// Maximum native Rust allocation bytes charged per module evaluation (32 MiB).
pub(crate) const MAX_NATIVE_ALLOC_BYTES: usize = 32_usize * 1024_usize * 1024_usize;

/// Maximum nesting depth permitted while unpacking a single Starlark call argument.
pub(crate) const MAX_UNPACK_DEPTH: usize = 64_usize;
/// Maximum flattened argument nodes unpacked in a single Starlark call (allows large constant lookup tables).
pub(crate) const MAX_ARG_UNPACK_NODES: usize = 32_768_usize;

/// Upper bound on worker threads used for parallel pack evaluation.
pub(crate) const MAX_PARALLEL_WORKERS: usize = 4_usize;

/// Display label for an unbound root `StarValueService` handle.
pub(crate) const DISP_ROOT_SERVICE: &str = "<ryo.star-value-service>";
/// Context separator joining a module path and diagnostic reason.
pub(crate) const ERR_CTX_SEP: &str = ": ";
/// Diagnostic when a library index is out of bounds during topological planning.
pub(crate) const ERR_LIBRARY_INDEX: &str = "library index out of bounds";
/// Diagnostic when a planned library slot is missing or already consumed.
pub(crate) const ERR_LIBRARY_SLOT: &str = "missing planned library slot";
/// Diagnostic when an entry module omits its `QUERY` export.
pub(crate) const ERR_MISSING_QUERY: &str = "missing top-level `QUERY` export";
/// Diagnostic when `QUERY` does not hold a native query builder value.
pub(crate) const ERR_VM_EXPORT_NOT_QUERY: &str =
    "non-query `QUERY` export must be constructed with query(...)";
/// Diagnostic when a Starlark argument exceeds the nesting depth cap.
pub(crate) const ERR_VM_UNPACK_DEPTH: &str = "Starlark argument exceeds nesting depth budget";
/// Diagnostic when a Starlark argument exceeds the total unpacked node cap.
pub(crate) const ERR_VM_UNPACK_NODES: &str = "Starlark argument exceeds node unpack budget";
/// Diagnostic when a module exceeds the VM heap allocation budget.
pub(crate) const ERR_EVAL_HEAP: &str = "Starlark evaluation exceeded maximum heap budget";
/// Diagnostic when a module exceeds the native Rust allocation budget.
pub(crate) const ERR_NATIVE_BUDGET: &str = "Starlark evaluation exceeded native allocation budget";
/// Diagnostic when an internal evaluation context is missing from `Evaluator::extra`.
pub(crate) const ERR_MISSING_EVAL_CTX: &str = "missing internal Starlark evaluation context";
/// Diagnostic when an argument unpacking stack underflows.
pub(crate) const ERR_LOWER_STACK: &str = "malformed query unpacking stack";
/// Diagnostic when a parallel Starlark worker thread panics.
pub(crate) const ERR_WORKER_PANIC: &str = "Starlark worker thread panicked";
/// Diagnostic when a per-module variable sequence counter overflows.
pub(crate) const ERR_VAR_OVERFLOW: &str = "variable id counter overflow";
/// Diagnostic when a Starlark dictionary passed to a native call has a non-string key.
pub(crate) const ERR_DICT_KEY_STR: &str = "dictionary keys passed to ryo functions must be strings";
/// Diagnostic when an unsupported Starlark value type is passed to a native call.
pub(crate) const ERR_UNSUPPORTED_ARG_TYPE: &str =
    "unsupported Starlark argument type passed to ryo function";
/// Diagnostic when `-` is applied to a non-scalar native handle.
pub(crate) const ERR_NOT_SCALAR_SUB: &str =
    "subtraction is only supported on property references and scalar expressions";
