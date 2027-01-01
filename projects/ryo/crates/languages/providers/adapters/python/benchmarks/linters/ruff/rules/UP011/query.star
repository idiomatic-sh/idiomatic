load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    a = child("call-arguments")
    return select.ast("call").has(
        field("func", ["name", "attribute"], qualified_name = "functools.lru_cache").first(),
        parent("decorator"),
        a,
    ).emit(a)

def arm1():
    a = child("call-arguments")
    return select.ast("call").has(
        field("func", ["name", "attribute"], qualified_name = "functools.lru_cache").first(),
        parent("decorator"),
        a.has(child()),
    ).emit(a)

QUERY = query(
    arm0(),
    unless = arm1(),
    suppress = suppress(["UP011"]),
)
