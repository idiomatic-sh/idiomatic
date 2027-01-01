load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    v = child("constant")
    return select.ast("call").has(field("func", ["name", "attribute"], qualified_name = ["trio.sleep", "anyio.sleep"]), child("call-arguments").count(child(), 1).has(v)).has(v.numeric_float.is_(0), v.numeric_order.is_(gt("i100000000000000000000000000015180")))

def arm1():
    v = child("constant")
    return select.ast("call").has(field("func", ["name", "attribute"], qualified_name = ["trio.sleep", "anyio.sleep"]), child("call-arguments").count(child(), 1).has(v)).has(v.numeric_float.is_(1), v.numeric_order.is_(gt("i100000000000000000000000000015180")))

def arm2(branch):
    f = field("func", ["name", "attribute"], qualified_name = ["trio.sleep", "anyio.sleep"])
    a = field("arg", "identifier")
    v = field("value", "constant")
    base = select.ast("call").has(f, child("call-arguments").count(child(), 1).has(child("keyword").has(a, v))).has(v.numeric_float.is_(0), v.numeric_order.is_(gt("i100000000000000000000000000015180")))
    if branch == 0:
        return base.has(f.qualified_name.is_("trio.sleep"), a.text.is_("seconds"))
    else:
        return base.has(f.qualified_name.is_("anyio.sleep"), a.text.is_("delay"))

def arm3(branch):
    f = field("func", ["name", "attribute"], qualified_name = ["trio.sleep", "anyio.sleep"])
    a = field("arg", "identifier")
    v = field("value", "constant")
    base = select.ast("call").has(f, child("call-arguments").count(child(), 1).has(child("keyword").has(a, v))).has(v.numeric_float.is_(1), v.numeric_order.is_(gt("i100000000000000000000000000015180")))
    if branch == 0:
        return base.has(f.qualified_name.is_("trio.sleep"), a.text.is_("seconds"))
    else:
        return base.has(f.qualified_name.is_("anyio.sleep"), a.text.is_("delay"))

QUERY = query(
    [arm0(), arm1()] + [arm2(branch) for branch in range(2)] + [arm3(branch) for branch in range(2)],
    suppress = suppress(["ASYNC116"]),
)
