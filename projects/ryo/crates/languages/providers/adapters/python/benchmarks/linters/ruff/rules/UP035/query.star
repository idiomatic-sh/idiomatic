load("python/ruff/noqa-directives.star", "suppress")

BUCKETS = [
    ("collections", ["AsyncGenerator", "AsyncIterable", "AsyncIterator", "Awaitable", "ByteString", "Callable", "Collection", "Container", "Coroutine", "Generator", "Hashable", "ItemsView", "Iterable", "Iterator", "KeysView", "Mapping", "MappingView", "MutableMapping", "MutableSequence", "MutableSet", "Reversible", "Sequence", "Set", "Sized", "ValuesView"]),
    ("pipes", ["quote"]),
    ("typing_extensions", ["AbstractSet", "AnyStr", "AsyncIterable", "AsyncIterator", "Awaitable", "BinaryIO", "Callable", "ClassVar", "Collection", "Container", "Coroutine", "DefaultDict", "Dict", "FrozenSet", "Generic", "Hashable", "IO", "ItemsView", "Iterable", "Iterator", "KeysView", "List", "Mapping", "MappingView", "Match", "MutableMapping", "MutableSequence", "MutableSet", "Optional", "Pattern", "Reversible", "Sequence", "Set", "Sized", "TYPE_CHECKING", "Text", "TextIO", "Tuple", "Type", "Union", "ValuesView", "cast", "no_type_check", "no_type_check_decorator", "ChainMap", "Counter", "Deque", "ForwardRef", "NoReturn", "Final", "OrderedDict", "Annotated", "Concatenate", "Literal", "NewType", "ParamSpecArgs", "ParamSpecKwargs", "TypeAlias", "TypeGuard", "get_args", "get_origin"]),
    ("mypy_extensions", ["NoReturn", "TypedDict"]),
    ("typing", ["AsyncGenerator", "AsyncIterable", "AsyncIterator", "Awaitable", "ByteString", "Collection", "Container", "Coroutine", "Generator", "Hashable", "ItemsView", "Iterable", "Iterator", "KeysView", "Mapping", "MappingView", "MutableMapping", "MutableSequence", "MutableSet", "Reversible", "Sequence", "Sized", "ValuesView", "Callable"]),
    ("typing", ["ChainMap", "Counter", "OrderedDict"]),
    ("typing", ["Match", "Pattern"]),
    ("typing.io", ["BinaryIO", "IO", "TextIO"]),
    ("typing.re", ["Match", "Pattern"]),
]

def arm_bucket(mod, names):
    a = field("names", "alias").has(field("name", "identifier", text = names))
    return select.ast("import-from").has(
        field("module", "identifier", text = mod),
        a.first(),
    ).keyed(a)

def arm9():
    a = field("names", "alias")
    return select.ast("import-from").has(
        field("module", "identifier", text = "typing"),
        a.has(field("name", "identifier", text = ["AsyncContextManager", "ContextManager", "AbstractSet", "Tuple", "List", "FrozenSet", "Dict", "Type", "Set", "Deque", "DefaultDict"])),
    ).keyed(a)

def arm10():
    d = child("dot")
    m = field("module", "identifier")
    a = field("names", "alias")
    return select.ast("import-from").has(d.first(), m, a).has(d.end.is_(le(m.start))).keyed(a)

QUERY = query(
    [arm_bucket(mod, names) for mod, names in BUCKETS] + [arm9()],
    unless = arm10(),
    suppress = suppress(["UP035"]),
)
