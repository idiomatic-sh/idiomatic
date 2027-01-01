load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    s = field("iter", "set")
    return select.ast(["for", "async-for"]).has(s.no(field("elts", not_("constant")))).emit(s)

def arm1():
    s = field("iter", "set")
    return select.ast("comprehension").has(s.no(field("elts", not_("constant")))).emit(s)

def arm2():
    e1 = field("elts", "constant")
    e2 = field("elts", "constant")
    return select.ast("set").has(e1, e2).has(e1.start.is_(lt(e2.start)), e1.expression_key.is_(e2.expression_key))

def arm3():
    e1 = field("elts", "constant")
    e2 = field("elts", "constant")
    return select.ast("set").has(e1, e2).has(e1.start.is_(lt(e2.start)), e1.numeric_order.is_(e2.numeric_order))

def arm4():
    e1 = field("elts", "constant", text = "True")
    e2 = field("elts", "constant")
    return select.ast("set").has(e1.first(), e2).has(e1.start.is_(not_(e2.start)), e2.numeric_float.is_(0), e2.numeric_value.is_(1))

def arm5():
    e1 = field("elts", "constant", text = "True")
    e2 = field("elts", "constant")
    return select.ast("set").has(e1.first(), e2).has(e1.start.is_(not_(e2.start)), e2.numeric_float.is_(1), e2.numeric_order.is_("fbff0000000000000"))

def arm6():
    e1 = field("elts", "constant", text = "False")
    e2 = field("elts", "constant")
    return select.ast("set").has(e1.first(), e2).has(e1.start.is_(not_(e2.start)), e2.numeric_float.is_(0), e2.numeric_value.is_(0))

def arm7():
    e1 = field("elts", "constant", text = "False")
    e2 = field("elts", "constant")
    return select.ast("set").has(e1.first(), e2).has(e1.start.is_(not_(e2.start)), e2.numeric_float.is_(1), e2.numeric_order.is_(["f8000000000000000", "f7fffffffffffffff"]))

def arm8():
    e1 = field("elts", "constant", text = "False")
    e2 = field("elts", "constant")
    return select.ast("set").has(e1.first(), e2).has(e1.start.is_(not_(e2.start)), e2.text.is_(["0j", "0J", "0.0j", "0.0J"]))

def arm9():
    e1 = field("elts", "constant", numeric_float = 0, numeric_value = 1)
    e2 = field("elts", "constant")
    return select.ast("set").has(e1.first(), e2).has(e1.start.is_(not_(e2.start)), e2.numeric_float.is_(1), e2.numeric_order.is_("fbff0000000000000"))

def arm10():
    e1 = field("elts", "constant", numeric_float = 0, numeric_value = 0)
    e2 = field("elts", "constant")
    return select.ast("set").has(e1.first(), e2).has(e1.start.is_(not_(e2.start)), e2.numeric_float.is_(1), e2.numeric_order.is_(["f8000000000000000", "f7fffffffffffffff"]))

def arm11():
    e1 = field("elts", "constant", numeric_float = 0, numeric_value = 0)
    e2 = field("elts", "constant")
    return select.ast("set").has(e1.first(), e2).has(e1.start.is_(not_(e2.start)), e2.text.is_(["0j", "0J", "0.0j", "0.0J"]))

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    unless = [
        arm2(),
        arm3(),
        arm4(),
        arm5(),
        arm6(),
        arm7(),
        arm8(),
        arm9(),
        arm10(),
        arm11(),
    ],
    suppress = suppress(["PLC0208"]),
)
