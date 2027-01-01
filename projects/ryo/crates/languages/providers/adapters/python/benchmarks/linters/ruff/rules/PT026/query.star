load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    f = select.ast("attribute")
    d = parent("decorator")
    return f.has(d).has(f.qualified_name.is_("pytest.mark.usefixtures")).emit(d)

def arm1():
    f = field("func", "attribute")
    d = parent("decorator")
    return select.ast("call").has(f, d).no(child("call-arguments").has(child())).has(f.qualified_name.is_("pytest.mark.usefixtures")).emit(d)

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress(["PT026"]),
)
