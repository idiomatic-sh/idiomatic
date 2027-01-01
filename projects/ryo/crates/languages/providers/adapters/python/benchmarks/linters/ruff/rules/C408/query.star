load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    f = field("func", ["name", "attribute"])
    return select.ast("call").has(f).no(
        child("call-arguments").has(child(not_("keyword"))),
        child("call-arguments").has(child("keyword").no(field("arg", "identifier"))),
    ).has(f.qualified_name.is_("builtins.dict"))

def arm1():
    f = field("func", ["name", "attribute"])
    return select.ast("call").has(f).no(child("call-arguments").has(child())).has(f.qualified_name.is_(["builtins.list", "builtins.tuple"]))

QUERY = query(
    [arm0(), arm1()],
    suppress = suppress(["C408"]),
)
