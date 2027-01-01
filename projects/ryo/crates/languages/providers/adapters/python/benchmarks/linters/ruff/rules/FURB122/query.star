load("python/ruff/noqa-directives.star", "suppress")

IO_OPEN_FNS = [
    "builtins.open", "io.open", "io.open_code", "os.fdopen", "io.IOBase",
    "io.RawIOBase", "io.BufferedIOBase", "io.TextIOBase", "io.BytesIO",
    "io.StringIO", "io.BufferedReader", "io.BufferedWriter", "io.BufferedRandom",
    "io.BufferedRWPair", "io.TextIOWrapper", "io.FileIO",
]
IO_SUB_TYPES = [
    "typing.IO", "typing.BinaryIO", "typing.TextIO",
    "typing_extensions.IO", "typing_extensions.BinaryIO", "typing_extensions.TextIO",
    "_typeshed.IO", "_typeshed.BinaryIO", "_typeshed.TextIO",
]
IO_ANN_TYPES = IO_SUB_TYPES + [
    "io.IOBase", "io.RawIOBase", "io.BufferedIOBase", "io.TextIOBase",
    "io.BytesIO", "io.StringIO", "io.BufferedReader", "io.BufferedWriter",
    "io.BufferedRandom", "io.BufferedRWPair", "io.TextIOWrapper", "io.FileIO",
]
PATH_QNS = ["pathlib.Path", "pathlib.PosixPath", "pathlib.WindowsPath"]
RUNTIME_BUILTINS = [
    "ArithmeticError", "AssertionError", "AttributeError", "BaseException",
    "BlockingIOError", "BrokenPipeError", "BufferError", "BytesWarning",
    "ChildProcessError", "ConnectionAbortedError", "ConnectionError",
    "ConnectionRefusedError", "ConnectionResetError", "DeprecationWarning",
    "EOFError", "Ellipsis", "EnvironmentError", "Exception", "False",
    "FileExistsError", "FileNotFoundError", "FloatingPointError", "FutureWarning",
    "GeneratorExit", "IOError", "ImportError", "ImportWarning", "IndentationError",
    "IndexError", "InterruptedError", "IsADirectoryError", "KeyError",
    "KeyboardInterrupt", "LookupError", "MemoryError", "ModuleNotFoundError",
    "NameError", "None", "NotADirectoryError", "NotImplemented",
    "NotImplementedError", "OSError", "OverflowError", "PendingDeprecationWarning",
    "PermissionError", "ProcessLookupError", "RecursionError", "ReferenceError",
    "ResourceWarning", "RuntimeError", "RuntimeWarning", "StopAsyncIteration",
    "StopIteration", "SyntaxError", "SyntaxWarning", "SystemError", "SystemExit",
    "TabError", "TimeoutError", "True", "TypeError", "UnboundLocalError",
    "UnicodeDecodeError", "UnicodeEncodeError", "UnicodeError",
    "UnicodeTranslateError", "UnicodeWarning", "UserWarning", "ValueError",
    "Warning", "WindowsError", "ZeroDivisionError",
    "abs", "aiter", "all", "anext", "any", "ascii", "bin", "bool", "breakpoint",
    "bytearray", "bytes", "callable", "chr", "classmethod", "compile", "complex",
    "copyright", "credits", "delattr", "dict", "dir", "divmod", "enumerate",
    "eval", "exec", "exit", "filter", "float", "format", "frozenset", "getattr",
    "globals", "hasattr", "hash", "help", "hex", "id", "input", "int",
    "isinstance", "issubclass", "iter", "len", "license", "list", "locals",
    "map", "max", "memoryview", "min", "next", "object", "oct", "open", "ord",
    "pow", "print", "property", "quit", "range", "repr", "reversed", "round",
    "set", "setattr", "slice", "sorted", "staticmethod", "str", "sum", "super",
    "tuple", "type", "vars", "zip",
    "__name__", "__doc__", "__package__", "__loader__", "__spec__", "__file__",
    "__cached__", "__builtins__", "__annotations__", "__build_class__",
    "__debug__", "__import__",
]
FN_MOD = ["function-def", "async-function-def", "module"]
FN_CLS = ["function-def", "async-function-def", "class-def"]
FN_KINDS = ["function-def", "async-function-def"]
SCOPE_OUT = ["function-def", "async-function-def", "class-def", "lambda"]
TC_QNS = ["typing.TYPE_CHECKING", "typing_extensions.TYPE_CHECKING"]

def write_body_check():
    return field("body", "expr").has(
        field("value", "call").has(
            field("func", "attribute").has(field("attr", "identifier", text = "write")),
            child("call-arguments").has(child(not_("keyword")).no(before(), after())).no(child("keyword")),
        ),
    ).first()

def for_write(recv_branch):
    return select.ast("for").has(
        write_body_check(),
        field("body", "expr").has(field("value", "call").has(field("func", "attribute").has(recv_branch))),
    ).no(field("orelse")).count(field("body"), 1)

def open_call(is_path):
    if is_path:
        return field("func", "attribute").has(
            field("value", "call").has(field("func", ["name", "attribute"], qualified_name = PATH_QNS)),
            field("attr", "identifier", text = "open"),
        )
    return field("func", ["name", "attribute"], qualified_name = IO_OPEN_FNS)

def arm_with_or_assign(is_with, is_path):
    recv = field("value", "name")
    lhs = declaration("name")
    if is_with:
        src = parent("withitem").has(parent("with"), field("context-expr", "call").has(open_call(is_path)))
    else:
        src = parent("assign").has(field("value", "call").has(open_call(is_path)))
    return for_write(recv.has(lhs.has(src))).has(lhs.binding_writes.is_(0), lhs.binding_state.is_("unique-declaration"), lhs.start.is_(lt(recv.start)))

def arm_arg(is_sub):
    p = declaration("arg")
    ann = field("annotation", "subscript").has(field("value", ["name", "attribute"], qualified_name = IO_SUB_TYPES)) if is_sub else field("annotation", ["name", "attribute"], qualified_name = IO_ANN_TYPES)
    return for_write(field("value", "name").has(p.has(ann))).has(p.binding_writes.is_(0))

def arm_ann(is_sub):
    recv = field("value", "name")
    lhs = declaration("name")
    ann = field("annotation", "subscript").has(field("value", ["name", "attribute"], qualified_name = IO_SUB_TYPES)) if is_sub else field("annotation", ["name", "attribute"], qualified_name = IO_ANN_TYPES)
    return for_write(recv.has(lhs.has(parent("ann-assign").has(ann)))).has(lhs.binding_writes.is_(0), lhs.start.is_(lt(recv.start)))

def arm_fn_ret(is_sub):
    recv = field("value", "name")
    lhs = declaration("name")
    ret = field("returns", "subscript").has(field("value", ["name", "attribute"], qualified_name = IO_SUB_TYPES)) if is_sub else field("returns", ["name", "attribute"], qualified_name = IO_ANN_TYPES)
    return for_write(
        recv.has(
            lhs.has(
                parent("assign").has(
                    field("value", "call").has(
                        field("func", "name").has(
                            declaration("function-def").has(ret).no(
                                contains(["yield", "yield-from"], outside = SCOPE_OUT),
                                field("body", FN_KINDS).has(field("args", "arguments").has(contains(["yield", "yield-from"]))),
                                field("body", "class-def").has(child("call-arguments").has(contains(["yield", "yield-from"]))),
                            ),
                        ),
                    ),
                ),
            ),
        ),
    ).has(lhs.binding_writes.is_(0), lhs.start.is_(lt(recv.start)))

def loop_with_target(direct, out_kinds):
    if direct:
        lp = contains("for", outside = out_kinds)
        t = field("target", "name")
        return lp, t, lp.has(t), []
    t = contains("name", outside = out_kinds)
    lp = ancestor("for", outside = out_kinds)
    tgt = field("target")
    return lp, t, t.has(lp.has(tgt)), [t.start.is_(ge(tgt.start)), t.end.is_(le(tgt.end))]

def unless_global_nonlocal(direct):
    lp, t, lp_b, extra = loop_with_target(direct, FN_CLS)
    base = select.ast(FN_CLS).has(
        lp_b,
        contains(["global", "nonlocal"], outside = FN_CLS, scope_id = lp.scope_id).has(field("names", "identifier", text = t.static_name)).first(),
    )
    return (base.has(*extra) if extra else base).emit(lp)

def unless_prior_decl(direct):
    lp, t, lp_b, extra = loop_with_target(direct, FN_KINDS)
    base = select.ast(FN_MOD).has(
        lp_b,
        contains(["name", "arg", "alias", "function-def", "async-function-def", "class-def"], outside = FN_KINDS, binding_id = t.binding_id, binding_access = "declaration", start = lt(lp.start)).no(
            parent("delete"),
            parent("ann-assign").no(field("value")),
            ancestor("if").has(field("test", ["name", "attribute"], qualified_name = TC_QNS)),
        ).first(),
    )
    return (base.has(*extra) if extra else base).emit(lp)

def unless_tc_reassigned(direct):
    if direct:
        lp = contains("for")
        t = field("target", "name")
        lp_b = lp.has(t)
        extra = []
    else:
        t = contains("name")
        lp = ancestor("for")
        tgt = field("target")
        lp_b = t.has(lp.has(tgt))
        extra = [t.start.is_(ge(tgt.start)), t.end.is_(le(tgt.end))]
    base = select.ast("module").has(
        field("body", "assign").has(field("targets", "attribute").has(field("attr", "identifier", text = "TYPE_CHECKING"))).first(),
        lp_b,
        field("body", "if").has(
            field("test", "attribute", qualified_name = TC_QNS),
            field("body").has(contains("name", binding_id = t.binding_id, binding_access = "declaration", start = lt(lp.start))),
        ).first(),
    )
    return (base.has(*extra) if extra else base).emit(lp)

def unless_prior_except(direct):
    lp, t, lp_b, extra = loop_with_target(direct, FN_KINDS)
    base = select.ast(FN_MOD).has(
        lp_b,
        contains("except-handler", outside = FN_KINDS, scope_id = lp.scope_id).has(field("name", "identifier", binding_id = t.binding_id, start = lt(lp.start))).first(),
    )
    return (base.has(*extra) if extra else base).emit(lp)

def unless_prior_read(direct):
    lp, t, lp_b, extra = loop_with_target(direct, FN_KINDS)
    base = select.ast(FN_MOD).has(
        lp_b,
        contains("name", binding_id = t.binding_id, binding_access = ["read", "read-write"], start = lt(lp.start)).first(),
    )
    return (base.has(*extra) if extra else base).emit(lp)

def unless_after_read(direct):
    lp, t, lp_b, extra = loop_with_target(direct, FN_KINDS)
    r = contains("name", binding_id = t.binding_id, binding_access = ["read", "read-write"], start = ge(lp.end))
    base = select.ast(FN_MOD).has(
        lp_b,
        r.first(),
    ).no(
        contains("name", outside = FN_KINDS, binding_id = t.binding_id, binding_access = "write", start = ge(lp.end), end = lt(r.start)),
    )
    return (base.has(*extra) if extra else base).emit(lp)

QUERY = query(
    [
        arm_with_or_assign(True, False),
        arm_with_or_assign(True, True),
        arm_with_or_assign(False, False),
        arm_with_or_assign(False, True),
        arm_arg(False),
        arm_arg(True),
        arm_ann(False),
        arm_ann(True),
        arm_fn_ret(False),
        arm_fn_ret(True),
    ],
    unless = [
        select.ast("for").has(field("target", "name", static_name = RUNTIME_BUILTINS)),
        select.ast("for").has(field("target").has(contains("name", static_name = RUNTIME_BUILTINS))),
    ]
    + [unless_global_nonlocal(d) for d in [True, False]]
    + [unless_prior_decl(d) for d in [True, False]]
    + [unless_tc_reassigned(d) for d in [True, False]]
    + [unless_prior_except(d) for d in [True, False]]
    + [unless_prior_read(d) for d in [True, False]]
    + [unless_after_read(d) for d in [True, False]],
    suppress = suppress(["FURB122"]),
)
