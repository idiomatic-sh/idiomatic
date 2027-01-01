load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    f = field("func", ["name", "attribute"])
    return select.ast(["list-comp", "set-comp"]).has(parent("call-arguments").has(parent("call").has(f))).no(after(), before("keyword"), field("elt", "await"), field("elt").has(contains("await")), field("generators", "comprehension").has(child("name-token", text = "async"))).has(f.qualified_name.is_(["builtins.any", "builtins.all"]))

QUERY = query(
    arm0(),
    suppress = suppress(["C419", "PIE802"]),
)
