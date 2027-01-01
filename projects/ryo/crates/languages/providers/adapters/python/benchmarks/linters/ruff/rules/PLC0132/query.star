load("python/ruff/noqa-directives.star", "suppress")

TV_QNS = [
    "typing.TypeVar", "typing_extensions.TypeVar", "_typeshed.TypeVar",
    "typing.ParamSpec", "typing_extensions.ParamSpec", "_typeshed.ParamSpec",
    "typing.TypeVarTuple", "typing_extensions.TypeVarTuple", "_typeshed.TypeVarTuple",
    "typing.NewType", "typing_extensions.NewType", "_typeshed.NewType",
]

def arm0():
    s = child("constant")
    c = field("value", "call")
    t = field("targets", "name")
    return select.ast("assign").has(
        t.first(),
        c.has(
            field("func", ["name", "attribute"], qualified_name = TV_QNS),
            child("call-arguments").has(s.has(child("string-part")).no(after()).first()).no(child("keyword").has(field("arg", "identifier", text = "name"))).first(),
        ),
    ).count(field("targets"), 1).has(t.static_name.is_(not_(s.string_decoded))).emit(c)

def arm1():
    s = field("value", "constant")
    c = field("value", "call")
    t = field("targets", "name")
    return select.ast("assign").has(
        t.first(),
        c.has(
            field("func", ["name", "attribute"], qualified_name = TV_QNS),
            child("call-arguments").has(child("keyword").has(field("arg", "identifier", text = "name"), s.has(child("string-part")).first()).first()).first(),
        ),
    ).count(field("targets"), 1).has(t.static_name.is_(not_(s.string_decoded))).emit(c)

QUERY = query(
    [arm0(), arm1()],
    suppress = suppress(["PLC0132"]),
)
