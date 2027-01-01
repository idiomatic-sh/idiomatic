load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    f = select.ast(["name", "attribute"])
    d = parent("decorator")
    return f.has(d).has(f.qualified_name.is_("pytest.yield_fixture")).emit(d)

def arm1():
    f = field("func", ["name", "attribute"])
    d = parent("decorator")
    return select.ast("call").has(f, d).has(f.qualified_name.is_("pytest.yield_fixture")).emit(d)

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress(["PT020"]),
)
