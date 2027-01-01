load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    n = field("name", "identifier", starts_with = "_", ends_with = not_("_"))
    return select.ast(["type-var", "type-var-tuple", "param-spec"]).has(n).no(parent("type-alias"), parent("type-params").has(parent("type-alias"))).emit(n)

QUERY = query(
    arm0(),
    suppress = suppress(["UP049"]),
)
