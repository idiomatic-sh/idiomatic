load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    f = field("func", ["name", "attribute"])
    z = child("constant", numeric_float = 0, numeric_value = 0)
    return select.ast("call").has(f, child("call-arguments").has(z.first()).no(child("keyword")).count(child(), 2)).has(f.qualified_name.is_("builtins.range")).emit(z)

QUERY = query(
    arm0(),
    suppress = suppress(["PIE808"]),
)
