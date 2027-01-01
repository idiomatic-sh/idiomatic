load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    v = child("constant")
    return select.ast("call").has(field("func", ["name", "attribute"], qualified_name = ["trio.sleep", "anyio.sleep"]), child("call-arguments").count(child(), 1).has(v)).has(v.numeric_float.is_(0), v.numeric_value.is_(0))

def arm1(branch):
    f = field("func", ["name", "attribute"], qualified_name = ["trio.sleep", "anyio.sleep"])
    kw = child("keyword")
    v = field("value", "constant")
    base = select.ast("call").has(f, child("call-arguments").count(child(), 1).has(kw.has(v))).has(v.numeric_float.is_(0), v.numeric_value.is_(0))
    if branch == 0:
        return base.has(f.qualified_name.is_("trio.sleep"), kw.static_name.is_("seconds"))
    else:
        return base.has(f.qualified_name.is_("anyio.sleep"), kw.static_name.is_("delay"))

QUERY = query(
    [arm0()] + [arm1(branch) for branch in range(2)],
    suppress = suppress(["ASYNC115"]),
)
