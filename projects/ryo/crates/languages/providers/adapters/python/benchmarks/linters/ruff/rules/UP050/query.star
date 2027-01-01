load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    kw = select.ast("keyword")
    v = field("value", ["name", "attribute"])
    return kw.has(field("arg", "identifier"), v, parent("call-arguments").has(parent("class-def"))).has(kw.static_name.is_("metaclass"), v.qualified_name.is_("builtins.type"))

QUERY = query(
    arm0(),
    suppress = suppress(["UP050"]),
)
