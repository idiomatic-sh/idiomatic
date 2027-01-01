load("json/eslint-json/eslint-directives.star", "suppress")

def arm0():
    n = select.ast("number")
    return n.has(n.numeric_float.is_(0), n.numeric_value.is_(gt(9007199254740991)))

def arm1():
    n = select.ast("number")
    return n.has(n.numeric_float.is_(0), n.numeric_value.is_(lt((0 - 9007199254740991))))

def arm2():
    n = select.ast("number")
    return n.has(n.numeric_float.is_(0), n.numeric_digits.matches(r"^-?[0-9]{17,}$"))

def arm3():
    n = select.ast("number")
    return n.has(n.numeric_float.is_(1), n.numeric_order.is_(["ffff0000000000000", "f000fffffffffffff"]))

def arm4():
    n = select.ast("number")
    return n.has(n.numeric_float.is_(1), n.numeric_order.is_(["f8000000000000000", "f7fffffffffffffff"]), n.numeric_digits.matches(r"^-?[0-9.]*[1-9][0-9.]*[eE][+-]?[0-9]+$"))

def arm5():
    n = select.ast("number")
    return n.has(n.numeric_float.is_(1), n.numeric_order.is_(ge("f8000000000000001")), n.numeric_order.is_(le("f800fffffffffffff")))

def arm6():
    n = select.ast("number")
    return n.has(n.numeric_float.is_(1), n.numeric_order.is_(ge("f7ff0000000000000")), n.numeric_order.is_(le("f7ffffffffffffffe")))

def arm7():
    t = child("string-lit", matches = r"(?i)\x5cuD[89A-F]")
    return select.ast("string").has(t.has(t.text.matches(not_(r"^\x22(?:[^\x22\x5c]|\x5c[^u]|\x5cu(?:[0-9a-cA-Ce-fE-F][0-9a-fA-F]{3}|[dD][0-7][0-9a-fA-F]{2}|[dD][89aAbB][0-9a-fA-F]{2}\x5cu[dD][cCdDeEfF][0-9a-fA-F]{2}))*\x22$"))))

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
        arm3(),
        arm4(),
        arm5(),
        arm6(),
        arm7(),
    ],
    suppress = suppress(["no-unsafe-values"]),
)
