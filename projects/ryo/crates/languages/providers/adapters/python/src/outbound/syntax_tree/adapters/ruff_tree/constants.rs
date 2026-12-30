//! Fixed constants, canonical spellings, and Python builtin inventory for `ruff_tree`.

/// Single-byte replacement used to keep byte offsets invariant on invalid UTF-8 bytes.
pub(super) const UNREADABLE_BYTE: char = '\x01';

/// Extension identifying Python type stub files (`.pyi`).
pub(super) const STUB_EXTENSION: &str = ".pyi";

/// Empty source buffer used for manifest-only synthetic module trees.
pub(super) const EMPTY_SOURCE: &str = "";

/// Soft retained element cap for reusable worker-local child-span scratch.
pub(super) const CHILD_SPANS_SOFT_CAP: usize = 1024;

/// Soft retained element cap for reusable worker-local token CSR span buffer.
pub(super) const TOKEN_CSR_SOFT_CAP: usize = 32_768;

/// Soft retained element cap for reusable worker-local merged token span buffer.
pub(super) const TOKEN_MERGED_SOFT_CAP: usize = 512;

/// Soft retained entry cap for reusable worker-local semantic occurrence tables.
pub(super) const SEMANTIC_OCC_SOFT_CAP: usize = 4096;

/// Soft retained element cap for reusable worker-local per-binding semantic tables.
pub(super) const SEMANTIC_BINDINGS_SOFT_CAP: usize = 2048;

/// Soft retained element cap for reusable worker-local per-symbol semantic tables.
pub(super) const SEMANTIC_SYMBOLS_SOFT_CAP: usize = 1024;

/// Soft retained element cap for reusable worker-local scope and region tables.
pub(super) const SEMANTIC_SCOPES_SOFT_CAP: usize = 512;

/// Soft retained element cap for reusable worker-local auxiliary semantic buffers.
pub(super) const SEMANTIC_AUX_SOFT_CAP: usize = 256;

/// Soft retained byte cap for reusable on-demand `BindingTarget` formatting scratch.
pub(super) const TARGET_RENDER_BUF_SOFT_CAP: usize = 1024;

/// Soft retained byte cap for reusable worker-local UTF-8 fact formatting scratch.
pub(super) const TEXT_SCRATCH_SOFT_CAP: usize = 4_096;

/// Soft retained entry cap for reusable worker-local semantic-edge locate cache.
pub(super) const LOCATE_ENTRIES_SOFT_CAP: usize = 512;

/// Soft retained entry cap for reusable worker-local per-parent sorted child cache.
pub(super) const LOCATE_CHILDREN_SOFT_CAP: usize = 512;

/// Soft retained depth cap for reusable sub-AST pending-target stack.
pub(super) const LOCATE_PENDING_SOFT_CAP: usize = 16;

/// Standard Python package manifest filename.
pub(super) const PYPROJECT_NAME: &str = "pyproject.toml";

/// Suffix matching a nested Python package manifest path.
pub(super) const PYPROJECT_SUFFIX: &str = "/pyproject.toml";

/// PEP 586 literal typing form whose string arguments are literal values, not type annotations.
pub(super) const TYPING_LITERAL: &str = "Literal";

/// PEP 593 annotated typing form where only the first argument is a type annotation.
pub(super) const TYPING_ANNOTATED: &str = "Annotated";

/// Typing helper whose first argument is a type annotation (`typing.cast`).
pub(super) const TYPING_CAST: &str = "cast";

/// Typing helper accepting `bound`/`default` and constraint type annotations (`typing.TypeVar`).
pub(super) const TYPING_TYPE_VAR: &str = "TypeVar";

/// Typing helper whose second argument is a type annotation (`typing.TypeAliasType`).
pub(super) const TYPING_TYPE_ALIAS_TYPE: &str = "TypeAliasType";

/// Typing helper whose second argument is a type annotation (`typing.NewType`).
pub(super) const TYPING_NEW_TYPE: &str = "NewType";

/// PEP 613 explicit type-alias annotation (`typing.TypeAlias`).
pub(super) const TYPING_TYPE_ALIAS: &str = "TypeAlias";

/// PEP 484 functional `NamedTuple` constructor carrying field type annotations.
pub(super) const TYPING_NAMED_TUPLE: &str = "NamedTuple";

/// PEP 589 functional `TypedDict` constructor carrying field type annotations.
pub(super) const TYPING_TYPED_DICT: &str = "TypedDict";

/// PEP 612 parameter-specification constructor accepting `default=` type annotation.
pub(super) const TYPING_PARAM_SPEC: &str = "ParamSpec";

/// PEP 646 type-var-tuple constructor accepting `default=` type annotation.
pub(super) const TYPING_TYPE_VAR_TUPLE: &str = "TypeVarTuple";

/// Keyword name for `TypeVar(..., bound=...)`.
pub(super) const KW_BOUND: &str = "bound";

/// Keyword name for `TypeVar(..., default=...)`.
pub(super) const KW_DEFAULT: &str = "default";

/// Keyword name for `NamedTuple(..., fields=...)` / `TypedDict(..., fields=...)`.
pub(super) const KW_FIELDS: &str = "fields";

/// Non-field boolean keyword for `TypedDict(..., total=...)`.
pub(super) const KW_TOTAL: &str = "total";

/// Non-field boolean keyword for `TypedDict(..., closed=...)`.
pub(super) const KW_CLOSED: &str = "closed";

/// Canonical `BindingTarget` item key for string-literal initializers.
pub(super) const TARGET_STRING: &str = "string";

/// Sorted PEP 484 / 585 / 593 generic subscript carriers whose slice holds type expressions.
pub(super) const TYPE_CARRIER_SUBSCRIPTS: &[&str] = &[
    "AbstractSet",
    "AsyncContextManager",
    "AsyncGenerator",
    "AsyncIterable",
    "AsyncIterator",
    "Awaitable",
    "BinaryIO",
    "Callable",
    "ChainMap",
    "ClassVar",
    "Collection",
    "Concatenate",
    "Container",
    "ContextManager",
    "Coroutine",
    "Counter",
    "DefaultDict",
    "Deque",
    "Dict",
    "Final",
    "FrozenSet",
    "Generator",
    "Generic",
    "IO",
    "ItemsView",
    "Iterable",
    "Iterator",
    "KeysView",
    "List",
    "Mapping",
    "MappingView",
    "Match",
    "MutableMapping",
    "MutableSequence",
    "MutableSet",
    "NotRequired",
    "Optional",
    "OrderedDict",
    "Pattern",
    "Protocol",
    "ReadOnly",
    "Required",
    "Reversible",
    "Sequence",
    "Set",
    "TextIO",
    "Tuple",
    "Type",
    "TypeGuard",
    "TypeIs",
    "Union",
    "Unpack",
    "ValuesView",
    "dict",
    "frozenset",
    "list",
    "set",
    "tuple",
    "type",
];

/// Canonical module prefix for Python builtin identities.
pub(super) const BUILTIN_MODULE: &str = "builtins";

/// Python class-scope `__class__` cell identifier.
pub(super) const DUNDER_CLASS: &str = "__class__";

/// Special Python future-imports module name (`from __future__ import annotations`).
pub(super) const FUTURE_MODULE: &str = "__future__";

/// PEP 563 deferred annotations import name.
pub(super) const ANNOTATIONS_IMPORT: &str = "annotations";

/// Wildcard star-import token spelling.
pub(super) const WILDCARD_IMPORT: &str = "*";

/// Primary declaration item key in `BindingDeclaration`.
pub(super) const PRIMARY_DECL: &str = "primary";

/// Additional redeclaration item key in `BindingDeclaration`.
pub(super) const ADDITIONAL_DECL: &str = "additional";

/// Canonical declaration kind label for external `global` bindings.
pub(super) const KIND_GLOBAL: &str = "global";

/// Canonical declaration kind label for function definitions.
pub(super) const KIND_FUNCTION: &str = "function";

/// Canonical declaration kind label for class definitions.
pub(super) const KIND_CLASS: &str = "class";

/// Canonical declaration kind label for import bindings.
pub(super) const KIND_IMPORT: &str = "import";

/// Canonical declaration kind label for variable bindings.
pub(super) const KIND_VARIABLE: &str = "variable";

/// Canonical declaration kind label for annotation-only declarations.
pub(super) const KIND_ANNOTATION: &str = "annotation";

/// Canonical declaration kind label for PEP 695 type aliases.
pub(super) const KIND_TYPE_ALIAS: &str = "type-alias";

/// Canonical declaration kind label for loop targets.
pub(super) const KIND_LOOP: &str = "loop";

/// Canonical declaration kind label for exception handler bindings.
pub(super) const KIND_EXCEPTION: &str = "exception";

/// Canonical declaration kind label for PEP 695 type parameters.
pub(super) const KIND_TYPE_PARAM: &str = "type-param";

/// Canonical declaration kind label for function/lambda parameters.
pub(super) const KIND_PARAMETER: &str = "parameter";

/// Canonical declaration kind label for comprehension targets.
pub(super) const KIND_COMPREHENSION: &str = "comprehension";

/// Numeric radix prefixes.
pub(super) const HEX_LOWER: &str = "0x";
/// Uppercase hexadecimal radix prefix.
pub(super) const HEX_UPPER: &str = "0X";
/// Lowercase octal radix prefix.
pub(super) const OCT_LOWER: &str = "0o";
/// Uppercase octal radix prefix.
pub(super) const OCT_UPPER: &str = "0O";
/// Lowercase binary radix prefix.
pub(super) const BIN_LOWER: &str = "0b";
/// Uppercase binary radix prefix.
pub(super) const BIN_UPPER: &str = "0B";

/// Negative big-integer sortable key prefix.
pub(super) const NEG_BIGINT_PREFIX: &str = "i/";

/// Canonical `ExpressionKey` fragments.
pub(super) const KEY_NAME_OPEN: &str = "N(";
/// Canonical `None` literal key.
pub(super) const KEY_NONE: &str = "None";
/// Canonical `...` literal key.
pub(super) const KEY_ELLIPSIS: &str = "...";
/// Canonical `True` literal key.
pub(super) const KEY_BOOL_TRUE: &str = "Bool(1)";
/// Canonical `False` literal key.
pub(super) const KEY_BOOL_FALSE: &str = "Bool(0)";
/// Canonical bytes prefix.
pub(super) const KEY_BYTES_OPEN: &str = "Bytes(";
/// Canonical attribute prefix.
pub(super) const KEY_ATTR_OPEN: &str = "Attr(";
/// Canonical subscript prefix.
pub(super) const KEY_SUB_OPEN: &str = "Sub(";
/// Canonical subscript closer.
pub(super) const KEY_SUB_CLOSE: &str = "])";
/// Canonical slice prefix.
pub(super) const KEY_SLICE_OPEN: &str = "Slice(";
/// Canonical compare prefix.
pub(super) const KEY_CMP_OPEN: &str = "Cmp(";
/// Canonical call prefix.
pub(super) const KEY_CALL_OPEN: &str = "Call(";
/// Canonical double-star unpack marker.
pub(super) const KEY_DOUBLE_STAR: &str = "**";
/// Canonical tuple prefix.
pub(super) const KEY_TUPLE_OPEN: &str = "Tuple(";
/// Canonical list prefix.
pub(super) const KEY_LIST_OPEN: &str = "List(";
/// Canonical set prefix.
pub(super) const KEY_SET_OPEN: &str = "Set(";
/// Canonical dict prefix.
pub(super) const KEY_DICT_OPEN: &str = "Dict(";
/// Canonical starred prefix.
pub(super) const KEY_STAR_OPEN: &str = "Star(";
/// Canonical conditional prefix.
pub(super) const KEY_IF_OPEN: &str = "If(";
/// Canonical await prefix.
pub(super) const KEY_AWAIT_OPEN: &str = "Await(";
/// Canonical walrus prefix.
pub(super) const KEY_NAMED_OPEN: &str = "Named(";
/// Canonical walrus operator spelling.
pub(super) const KEY_WALRUS: &str = ":=";
/// Canonical yield prefix.
pub(super) const KEY_YIELD_OPEN: &str = "Yield(";
/// Canonical yield-from prefix.
pub(super) const KEY_YIELD_FROM_OPEN: &str = "YieldFrom(";
/// Canonical raw expression fallback prefix.
pub(super) const KEY_RAW_OPEN: &str = "Raw(";

/// Prefix for the Python `ruff_tree` provider behavioral identity digest.
pub(super) const IDENTITY_PREFIX: &str = "python:ruff_tree:target=";

/// Stable ASCII version tags for `PythonTargetVersion`.
pub(super) const TAG_PY37: &str = "Py37";
/// Stable ASCII tag for Python 3.8.
pub(super) const TAG_PY38: &str = "Py38";
/// Stable ASCII tag for Python 3.9.
pub(super) const TAG_PY39: &str = "Py39";
/// Stable ASCII tag for Python 3.10.
pub(super) const TAG_PY310: &str = "Py310";
/// Stable ASCII tag for Python 3.11.
pub(super) const TAG_PY311: &str = "Py311";
/// Stable ASCII tag for Python 3.12.
pub(super) const TAG_PY312: &str = "Py312";
/// Stable ASCII tag for Python 3.13.
pub(super) const TAG_PY313: &str = "Py313";
/// Stable ASCII tag for Python 3.14.
pub(super) const TAG_PY314: &str = "Py314";
/// Stable ASCII tag for Python 3.15.
pub(super) const TAG_PY315: &str = "Py315";
/// Stable ASCII tag for `Latest`.
pub(super) const TAG_LATEST: &str = "Latest";

/// Class-body implicit dunder `__module__`.
pub(super) const DUNDER_MODULE: &str = "__module__";
/// Class-body implicit dunder `__qualname__`.
pub(super) const DUNDER_QUALNAME: &str = "__qualname__";
/// Module-level implicit builtin/dunder names recognized by Ruff.
pub(super) const BUILTIN_WINDOWS_ERROR: &str = "WindowsError";
/// Module-level implicit dunder `__annotations__`.
pub(super) const DUNDER_ANNOTATIONS: &str = "__annotations__";
/// Module-level implicit dunder `__builtins__`.
pub(super) const DUNDER_BUILTINS: &str = "__builtins__";
/// Module-level implicit dunder `__warningregistry__`.
pub(super) const DUNDER_WARNING_REGISTRY: &str = "__warningregistry__";
/// Module-level implicit dunder `__file__`.
pub(super) const DUNDER_FILE: &str = "__file__";
/// Module-level implicit dunder `__cached__` (Python < 3.15).
pub(super) const DUNDER_CACHED: &str = "__cached__";
/// Module-level implicit dunder `__annotate__` (Python >= 3.14).
pub(super) const DUNDER_ANNOTATE: &str = "__annotate__";

/// Empty string sentinel for initialized slots and empty slices.
pub(super) const EMPTY_STR: &str = "";
/// Lowercase ASCII hexadecimal lookup table.
pub(super) const HEX_DIGITS: &[u8; 16] = b"0123456789abcdef";
/// Decimal zero literal spelling.
pub(super) const ZERO_DECIMAL: &str = "0";
/// Canonical constant-key prefix for integer values.
pub(super) const CONST_INT_PREFIX: &str = "I:";
/// Canonical constant-key prefix for string values.
pub(super) const CONST_STR_PREFIX: &str = "S:";
/// Canonical constant-key prefix for bytes values.
pub(super) const CONST_BYTES_PREFIX: &str = "B:";
/// Sortable key prefix for positive big integers.
pub(super) const POS_BIGINT_PREFIX: &str = "i2";
/// Sortable key for negative infinity float.
pub(super) const NEG_INF_KEY: &str = "i.";
/// Sortable key for positive infinity float.
pub(super) const POS_INF_KEY: &str = "i3";
