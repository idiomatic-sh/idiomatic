load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    f = field("func", ["name", "attribute"])
    e1 = field("elts")
    e2 = field("elts")
    return select.ast(["list", "tuple"]).has(parent("call-arguments").has(parent("call").has(f)), e1, e2).count(after(not_("keyword")), 1).has(f.qualified_name.is_("pytest.mark.parametrize"), e1.start.is_(lt(e2.start)), e1.expression_key.is_(e2.expression_key)).emit(e2)

def arm1():
    kw = select.ast("keyword")
    f = field("func", ["name", "attribute"])
    e1 = field("elts")
    e2 = field("elts")
    return kw.has(parent("call-arguments").has(parent("call").has(f)), field("value", ["list", "tuple"]).has(e1, e2)).has(f.qualified_name.is_("pytest.mark.parametrize"), kw.static_name.is_("argvalues"), e1.start.is_(lt(e2.start)), e1.expression_key.is_(e2.expression_key)).emit(e2)

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress(["PT014"]),
)
