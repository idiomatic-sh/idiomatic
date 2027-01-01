load("python/ruff/noqa-directives.star", "suppress")

NOT_PYI = not_(r"\.pyi$")
OUTSIDE_FN = ["expr", "assign", "ann-assign", "aug-assign", "return", "if", "for", "async-for", "while", "with", "async-with", "try", "try-star", "raise", "assert", "delete", "yield", "yield-from", "match", "arguments", "class-def", "constant"]
OUTSIDE_ANN = ["expr", "assign", "aug-assign", "return", "if", "for", "async-for", "while", "with", "async-with", "try", "try-star", "raise", "assert", "delete", "yield", "yield-from", "match", "arguments", "class-def", "function-def", "async-function-def", "constant"]
OUTSIDE_ARG = ["expr", "assign", "ann-assign", "aug-assign", "return", "if", "for", "async-for", "while", "with", "async-with", "try", "try-star", "raise", "assert", "delete", "yield", "yield-from", "match", "arguments", "class-def", "function-def", "async-function-def", "constant"]
STDLIB_GENERICS = [
    "builtins.list", "builtins.dict", "builtins.set", "builtins.frozenset", "builtins.tuple", "builtins.type",
    "collections.deque", "collections.defaultdict", "collections.OrderedDict", "collections.Counter", "collections.ChainMap",
    "collections.abc.Awaitable", "collections.abc.Coroutine", "collections.abc.AsyncIterable", "collections.abc.AsyncIterator",
    "collections.abc.AsyncGenerator", "collections.abc.Iterable", "collections.abc.Iterator", "collections.abc.Generator",
    "collections.abc.Reversible", "collections.abc.Container", "collections.abc.Collection", "collections.abc.Callable",
    "collections.abc.Set", "collections.abc.MutableSet", "collections.abc.Mapping", "collections.abc.MutableMapping",
    "collections.abc.Sequence", "collections.abc.MutableSequence", "collections.abc.ByteString", "collections.abc.MappingView",
    "collections.abc.KeysView", "collections.abc.ItemsView", "collections.abc.ValuesView",
    "re.Pattern", "re.Match", "contextlib.AbstractContextManager", "contextlib.AbstractAsyncContextManager",
    "asyncio.Future", "asyncio.Task", "dataclasses.Field", "functools.cached_property", "functools.partialmethod",
    "os.PathLike", "queue.LifoQueue", "queue.Queue", "queue.PriorityQueue", "queue.SimpleQueue",
    "shelve.BsdDbShelf", "shelve.DbfilenameShelf", "shelve.Shelf", "types.MappingProxyType",
    "weakref.WeakKeyDictionary", "weakref.WeakMethod", "weakref.WeakSet", "weakref.WeakValueDictionary",
]

def future_ann():
    return field("body", "import-from").has(
        field("module", "identifier", text = "__future__"),
        field("names", "alias").has(field("name", "identifier", text = "annotations")),
    ).first()

def union_arms():
    u0 = select.glob("**", path_matches = NOT_PYI).ast("bin-op", tag = "vbar")
    ret = field("returns")
    a0 = u0.has(ancestor(["function-def", "async-function-def"], outside = OUTSIDE_FN).has(ret)).no(ancestor("constant"), ancestor("module").has(future_ann())).has(ret.start.is_(le(u0.start)), u0.end.is_(le(ret.end)))

    a1 = select.glob("**", path_matches = NOT_PYI).ast("bin-op", tag = "vbar").has(ancestor("arg", outside = OUTSIDE_ARG)).no(ancestor("constant"), ancestor("module").has(future_ann()))

    u2 = select.glob("**", path_matches = NOT_PYI).ast("bin-op", tag = "vbar")
    ann = field("annotation")
    a2 = u2.has(ancestor("ann-assign", outside = OUTSIDE_ANN).has(ann).no(ancestor(["function-def", "async-function-def"]))).no(ancestor("constant"), ancestor("module").has(future_ann())).has(ann.start.is_(le(u2.start)), u2.end.is_(le(ann.end)))
    return [a0, a1, a2]

def sub_arms():
    v0 = select.glob("**", path_matches = NOT_PYI).ast(["name", "attribute"], qualified_name = STDLIB_GENERICS)
    s0 = parent("subscript")
    ret = field("returns")
    a0 = v0.has(
        s0.has(
            field("value", ["name", "attribute"], start = v0.start).first(),
            ancestor(["function-def", "async-function-def"], outside = OUTSIDE_FN).has(ret),
        ).no(ancestor("constant"), ancestor("module").has(future_ann())),
    ).has(ret.start.is_(le(s0.start)), s0.end.is_(le(ret.end))).emit(s0)

    v1 = select.glob("**", path_matches = NOT_PYI).ast(["name", "attribute"], qualified_name = STDLIB_GENERICS)
    s1 = parent("subscript")
    a1 = v1.has(
        s1.has(
            field("value", ["name", "attribute"], start = v1.start).first(),
            ancestor("arg", outside = OUTSIDE_ARG),
        ).no(ancestor("constant"), ancestor("module").has(future_ann())),
    ).emit(s1)

    v2 = select.glob("**", path_matches = NOT_PYI).ast(["name", "attribute"], qualified_name = STDLIB_GENERICS)
    s2 = parent("subscript")
    ann = field("annotation")
    a2 = v2.has(
        s2.has(
            field("value", ["name", "attribute"], start = v2.start).first(),
            ancestor("ann-assign", outside = OUTSIDE_ANN).has(ann).no(ancestor(["function-def", "async-function-def"])),
        ).no(ancestor("constant"), ancestor("module").has(future_ann())),
    ).has(ann.start.is_(le(s2.start)), s2.end.is_(le(ann.end))).emit(s2)
    return [a0, a1, a2]

QUERY = query(
    union_arms() + sub_arms(),
    suppress = suppress(["FA102"]),
)
