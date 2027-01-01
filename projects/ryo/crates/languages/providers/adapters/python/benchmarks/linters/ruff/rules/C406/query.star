load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    c = parent("call")
    f = field("func", "name")
    return select.ast(["list", "tuple"]).has(parent("call-arguments").has(c.has(f))).no(after(), before(), field("elts", not_("tuple")), field("elts", "tuple").no(field("elts")), field("elts", "tuple").count(field("elts"), 1), field("elts", "tuple").count(field("elts"), gt(2))).has(f.static_name.is_("dict"), f.qualified_name.is_("builtins.dict"), f.binding_state.is_("builtin")).emit(c)

QUERY = query(
    arm0(),
    suppress = suppress(["C406"]),
)
