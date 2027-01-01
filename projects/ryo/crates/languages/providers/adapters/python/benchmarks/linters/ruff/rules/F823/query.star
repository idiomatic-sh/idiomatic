load("python/ruff/noqa-directives.star", "suppress")

FN_LAMBDA = ["function-def", "async-function-def", "lambda"]
FN_CLS_LAMBDA = ["function-def", "async-function-def", "class-def", "lambda"]
BUILTIN_NAMES = [
    "__name__", "__doc__", "__package__", "__loader__", "__spec__", "__file__", "__cached__", "__builtins__", "__annotations__", "__all__", "__path__",
    "abs", "aiter", "all", "anext", "any", "ascii", "bin", "bool", "breakpoint", "bytearray", "bytes", "callable", "chr", "classmethod", "compile", "complex",
    "delattr", "dict", "dir", "divmod", "enumerate", "eval", "exec", "filter", "float", "format", "frozenset", "getattr", "globals", "hasattr", "hash",
    "help", "hex", "id", "input", "int", "isinstance", "issubclass", "iter", "len", "list", "locals", "map", "max", "memoryview", "min", "next",
    "object", "oct", "open", "ord", "pow", "print", "property", "range", "repr", "reversed", "round", "set", "setattr", "slice", "sorted", "staticmethod",
    "str", "sum", "super", "tuple", "type", "vars", "zip", "__import__",
    "ArithmeticError", "AssertionError", "AttributeError", "BaseException", "BlockingIOError", "BrokenPipeError", "BufferError", "BytesWarning",
    "ChildProcessError", "ConnectionAbortedError", "ConnectionError", "ConnectionRefusedError", "ConnectionResetError", "DeprecationWarning",
    "EOFError", "Ellipsis", "EncodingWarning", "EnvironmentError", "Exception", "FileExistsError", "FileNotFoundError", "FloatingPointError",
    "FutureWarning", "GeneratorExit", "IOError", "ImportError", "ImportWarning", "IndentationError", "IndexError", "InterruptedError",
    "IsADirectoryError", "KeyError", "KeyboardInterrupt", "LookupError", "MemoryError", "ModuleNotFoundError", "NameError", "NotADirectoryError",
    "NotImplemented", "NotImplementedError", "OSError", "OverflowError", "PendingDeprecationWarning", "PermissionError", "ProcessLookupError",
    "RecursionError", "ReferenceError", "ResourceWarning", "RuntimeError", "RuntimeWarning", "StopAsyncIteration", "StopIteration", "SyntaxError",
    "SyntaxWarning", "SystemError", "SystemExit", "TabError", "TimeoutError", "TypeError", "UnboundLocalError", "UnicodeDecodeError",
    "UnicodeEncodeError", "UnicodeError", "UnicodeTranslateError", "UnicodeWarning", "UserWarning", "ValueError", "Warning", "WindowsError", "ZeroDivisionError",
]

def arm0(branch):
    r = select.ast("name", binding_depth = gt(0), binding_access = "read" if branch == 0 else "read-write", binding_kind = not_(["parameter", "comprehension", "exception"]))
    fn = nearest(FN_LAMBDA, outside = "class-def")
    base = r.has(fn, shadowed()).no(ancestor("constant")).has(r.binding_id.is_(ge(fn.start)), r.binding_id.is_(lt(fn.end)))
    if branch == 0:
        return base.has(r.binding_id.is_(gt(r.start)))
    return base.has(r.binding_id.is_(ge(r.start)))

def arm1(branch):
    r = select.ast("name", binding_depth = gt(0), binding_access = "read" if branch == 0 else "read-write", binding_kind = not_(["parameter", "comprehension", "exception"]), static_name = BUILTIN_NAMES)
    fn = nearest(FN_LAMBDA, outside = "class-def")
    base = r.has(fn).no(ancestor("constant")).has(r.binding_id.is_(ge(fn.start)), r.binding_id.is_(lt(fn.end)))
    if branch == 0:
        return base.has(r.binding_id.is_(gt(r.start)))
    return base.has(r.binding_id.is_(ge(r.start)))

def arm2():
    dn = field("targets", "name")
    r = contains("name", outside = FN_CLS_LAMBDA, static_name = dn.static_name)
    return select.ast(FN_LAMBDA).has(field("body", "delete").has(dn), r).emit(r)

def arm3():
    w1 = field("targets", "name", binding_writes = gt(0))
    w2 = field("targets", "name", binding_id = w1.binding_id, start = gt(w1.start))
    r = contains("name", outside = FN_CLS_LAMBDA, binding_id = w1.binding_id)
    return select.ast(FN_LAMBDA).has(
        field("body", "assign").has(w1),
        field("body", "assign").has(w2),
        r,
    ).emit(r)

def arm4():
    r2 = select.ast("name", binding_depth = gt(0), binding_access = ["read", "read-write"], binding_kind = not_(["parameter", "comprehension", "exception"]))
    r1 = contains("name", outside = FN_CLS_LAMBDA, binding_id = r2.binding_id, binding_access = ["read", "read-write"], end = lt(r2.start))
    fn = nearest(FN_LAMBDA, outside = "class-def")
    return r2.has(
        r2.binding_id.is_(gt(r2.start)),
        fn.has(r1),
        r2.binding_id.is_(ge(fn.start)),
        r2.binding_id.is_(lt(fn.end)),
    )

QUERY = query(
    [arm0(0), arm0(1), arm1(0), arm1(1)],
    unless = [arm2(), arm3(), arm4()],
    suppress = suppress(["F823"]),
)
