load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    o = select.ast(["name", "attribute"])
    return o.has(parent("call-arguments").has(parent("class-def"))).has(o.qualified_name.is_("builtins.object"))

QUERY = query(
    arm0(),
    suppress = suppress(["UP004"]),
)
