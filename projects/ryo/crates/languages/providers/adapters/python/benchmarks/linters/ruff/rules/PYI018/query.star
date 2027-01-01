load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    t = field("targets", "name")
    f = field("func", ["name", "attribute"])
    return select.ast("assign").has(t, field("value", "call").has(f).first()).count(field("targets"), 1).has(t.static_name.matches(r"^_"), t.binding_reads.is_(0), f.qualified_name.is_(["typing.TypeVar", "typing.ParamSpec", "typing.TypeVarTuple", "typing_extensions.TypeVar", "typing_extensions.ParamSpec", "typing_extensions.TypeVarTuple"])).emit(t)

QUERY = query(
    arm0(),
    suppress = suppress(["PYI018"]),
)
