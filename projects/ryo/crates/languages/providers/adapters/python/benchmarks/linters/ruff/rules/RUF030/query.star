load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    c = field("msg", "call")
    f = field("func", ["name", "attribute"])
    return select.ast("assert").has(c.has(f)).has(f.qualified_name.is_("builtins.print")).emit(c)

QUERY = query(
    arm0(),
    suppress = suppress(["RUF030"]),
)
