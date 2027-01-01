load("python/ruff/noqa-directives.star", "suppress")

NOT_INIT = not_(r"(?:^|/)__init__\.py$")
SCOPE_OUT = ["function-def", "async-function-def", "class-def", "lambda"]
BUILTINS = [
    "__name__", "__doc__", "__package__", "__loader__", "__spec__", "__file__",
    "__cached__", "__builtins__", "__annotations__", "__all__", "__path__", "__debug__",
    "ArithmeticError", "AssertionError", "AttributeError", "BaseException",
    "BlockingIOError", "BrokenPipeError", "BufferError", "BytesWarning",
    "ChildProcessError", "ConnectionAbortedError", "ConnectionError",
    "ConnectionRefusedError", "ConnectionResetError", "DeprecationWarning",
    "EOFError", "Ellipsis", "EncodingWarning", "EnvironmentError", "Exception",
    "False", "FileExistsError", "FileNotFoundError", "FloatingPointError",
    "FutureWarning", "GeneratorExit", "IOError", "ImportError", "ImportWarning",
    "IndentationError", "IndexError", "InterruptedError", "IsADirectoryError",
    "KeyError", "KeyboardInterrupt", "LookupError", "MemoryError",
    "ModuleNotFoundError", "NameError", "None", "NotADirectoryError",
    "NotImplemented", "NotImplementedError", "OSError", "OverflowError",
    "PendingDeprecationWarning", "PermissionError", "ProcessLookupError",
    "RecursionError", "ReferenceError", "ResourceWarning", "RuntimeError",
    "RuntimeWarning", "StopAsyncIteration", "StopIteration", "SyntaxError",
    "SyntaxWarning", "SystemError", "SystemExit", "TabError", "TimeoutError",
    "True", "TypeError", "UnboundLocalError", "UnicodeDecodeError",
    "UnicodeEncodeError", "UnicodeError", "UnicodeTranslateError", "UnicodeWarning",
    "UserWarning", "ValueError", "Warning", "WindowsError", "ZeroDivisionError",
    "abs", "aiter", "all", "anext", "any", "ascii", "bin", "bool", "breakpoint",
    "bytearray", "bytes", "callable", "chr", "classmethod", "compile", "complex",
    "copyright", "credits", "delattr", "dict", "dir", "divmod", "enumerate", "eval",
    "exec", "exit", "filter", "float", "format", "frozenset", "getattr", "globals",
    "hasattr", "hash", "help", "hex", "id", "input", "int", "isinstance", "issubclass",
    "iter", "len", "license", "list", "locals", "map", "max", "memoryview", "min",
    "next", "object", "oct", "open", "ord", "pow", "print", "property", "quit",
    "range", "repr", "reversed", "round", "set", "setattr", "slice", "sorted",
    "staticmethod", "str", "sum", "super", "tuple", "type", "vars", "zip",
]

def arm0():
    a = select.glob("**", path_matches = NOT_INIT).ast("assign")
    t = field("targets", "name", static_name = "__all__")
    s = field("elts", "constant")
    return a.has(t.first(), field("value", ["list", "tuple"]).has(s.has(child("string-part")))).has(a.scope_id.is_(0), t.field_index.is_(0)).emit(s)

def arm1():
    a = select.glob("**", path_matches = NOT_INIT).ast(["ann-assign", "aug-assign"])
    s = field("elts", "constant")
    return a.has(field("target", "name", static_name = "__all__"), field("value", ["list", "tuple"]).has(s.has(child("string-part")))).has(a.scope_id.is_(0)).emit(s)

def arm2():
    a = select.glob("**", path_matches = NOT_INIT).ast("assign")
    t = field("targets", "name", static_name = "__all__")
    s = field("elts", "constant")
    return a.has(t.first(), field("value", "bin-op").has(field("left", ["list", "tuple"]).has(s.has(child("string-part"))))).has(a.scope_id.is_(0), t.field_index.is_(0)).emit(s)

def arm3():
    a = select.glob("**", path_matches = NOT_INIT).ast("assign")
    t = field("targets", "name", static_name = "__all__")
    s = field("elts", "constant")
    return a.has(t.first(), field("value", "bin-op").has(field("right", ["list", "tuple"]).has(s.has(child("string-part"))))).has(a.scope_id.is_(0), t.field_index.is_(0)).emit(s)

def arm4():
    a = select.glob("**", path_matches = NOT_INIT).ast("assign")
    t = field("targets", "name", static_name = "__all__")
    s = field("elts", "constant")
    return a.has(t.first(), field("value", "named-expr").has(field("value", ["list", "tuple"]).has(s.has(child("string-part"))))).has(a.scope_id.is_(0), t.field_index.is_(0)).emit(s)

def arm5():
    a = select.glob("**", path_matches = NOT_INIT).ast("assign")
    t = field("targets", "name", static_name = "__all__")
    s = field("elts", "constant")
    return a.has(
        t.first(),
        field("value", "call").has(
            field("func", ["name", "attribute"], qualified_name = ["builtins.list", "builtins.tuple"]),
            child("call-arguments").has(child(["list", "tuple", "set"]).has(s.has(child("string-part")))).no(child("keyword")),
        ),
    ).has(a.scope_id.is_(0), t.field_index.is_(0)).emit(s)

def all_holder(is_assign, s):
    if is_assign:
        return field("body", "assign").has(field("targets", "name", static_name = "__all__"), s.has(child("string-part")))
    return field("body", ["ann-assign", "aug-assign"]).has(field("target", "name", static_name = "__all__"), s.has(child("string-part")))

def unless_star(is_assign):
    s = contains("constant")
    return select.ast("module").has(
        all_holder(is_assign, s),
        field("body", "import-from").has(field("names", "alias").has(field("name", "identifier", text = "*"))).first(),
    ).emit(s)

def unless_def(is_assign):
    s = contains("constant")
    return select.ast("module").has(
        all_holder(is_assign, s),
        contains(["function-def", "async-function-def", "class-def"], outside = SCOPE_OUT, static_name = s.string_decoded).first(),
    ).emit(s)

def unless_name(is_assign):
    s = contains("constant")
    return select.ast("module").has(
        all_holder(is_assign, s),
        contains("name", outside = SCOPE_OUT, binding_depth = 0, binding_access = ["declaration", "write"], static_name = s.string_decoded).first(),
    ).emit(s)

def unless_alias(is_assign):
    s = contains("constant")
    return select.ast("module").has(
        all_holder(is_assign, s),
        contains("alias", outside = SCOPE_OUT, static_name = s.string_decoded).no(field("asname", "identifier")).first(),
    ).emit(s)

def unless_asname(is_assign):
    s = contains("constant")
    return select.ast("module").has(
        all_holder(is_assign, s),
        contains("alias", outside = SCOPE_OUT, static_name = s.string_decoded).has(field("asname", "identifier")).first(),
    ).emit(s)

QUERY = query(
    [arm0(), arm1(), arm2(), arm3(), arm4(), arm5()],
    unless = [
        unless_star(True),
        unless_star(False),
        unless_def(True),
        unless_def(False),
        unless_name(True),
        unless_name(False),
        unless_alias(True),
        unless_alias(False),
        unless_asname(True),
        unless_asname(False),
        select.ast("constant", string_decoded = BUILTINS).has(child("string-part"), ancestor("assign").has(field("targets", "name", static_name = "__all__"))),
        select.ast("constant", string_decoded = BUILTINS).has(child("string-part"), ancestor(["ann-assign", "aug-assign"]).has(field("target", "name", static_name = "__all__"))),
    ],
    suppress = suppress(["F822"]),
)
