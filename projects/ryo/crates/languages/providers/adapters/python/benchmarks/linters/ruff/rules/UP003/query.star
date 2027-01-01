load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    return select.ast("call").has(
        field("func", ["name", "attribute"], qualified_name = "builtins.type").first(),
        child("call-arguments").has(child("constant", text = not_(["None", "..."])).first()).count(child(), 1),
    )

QUERY = query(
    arm0(),
    suppress = suppress(["UP003"]),
)
