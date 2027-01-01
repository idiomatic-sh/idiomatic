load("python/ruff/noqa-directives.star", "suppress")

LIT_QNS = ["typing.Literal", "typing_extensions.Literal"]

def lit_val():
    return field("value", ["name", "attribute"], qualified_name = LIT_QNS).first()

def arm0():
    m1 = field("elts", not_("subscript"))
    m2 = field("elts", not_("subscript"), expression_key = m1.expression_key)
    return select.ast("subscript").has(lit_val(), field("slice", "tuple").has(m1, m2)).has(m1.start.is_(lt(m2.start))).emit(m2)

def arm1():
    m1 = field("elts", not_("subscript"))
    m2 = field("slice", not_(["subscript", "tuple"]), expression_key = m1.expression_key)
    return select.ast("subscript").has(lit_val(), field("slice", "tuple").has(m1, field("elts", "subscript").has(lit_val(), m2))).has(m1.start.is_(lt(m2.start))).emit(m2)

def arm2():
    m1 = field("elts", not_("subscript"))
    m2 = field("elts", not_("subscript"), expression_key = m1.expression_key)
    return select.ast("subscript").has(lit_val(), field("slice", "tuple").has(m1, field("elts", "subscript").has(lit_val(), field("slice", "tuple").has(m2)))).has(m1.start.is_(lt(m2.start))).emit(m2)

def arm3():
    m1 = field("slice", not_(["subscript", "tuple"]))
    m2 = field("elts", not_("subscript"), expression_key = m1.expression_key)
    return select.ast("subscript").has(lit_val(), field("slice", "tuple").has(field("elts", "subscript").has(lit_val(), m1), m2)).has(m1.start.is_(lt(m2.start))).emit(m2)

def arm4():
    m1 = field("elts", not_("subscript"))
    m2 = field("elts", not_("subscript"), expression_key = m1.expression_key)
    return select.ast("subscript").has(lit_val(), field("slice", "tuple").has(field("elts", "subscript").has(lit_val(), field("slice", "tuple").has(m1)), m2)).has(m1.start.is_(lt(m2.start))).emit(m2)

def arm5():
    m1 = field("slice", not_(["subscript", "tuple"]))
    m2 = field("slice", not_(["subscript", "tuple"]), expression_key = m1.expression_key)
    return select.ast("subscript").has(lit_val(), field("slice", "tuple").has(field("elts", "subscript").has(lit_val(), m1), field("elts", "subscript").has(lit_val(), m2))).has(m1.start.is_(lt(m2.start))).emit(m2)

def arm6():
    m1 = field("elts", not_("subscript"))
    m2 = field("elts", not_("subscript"), expression_key = m1.expression_key)
    return select.ast("subscript").has(lit_val(), field("slice", "tuple").has(field("elts", "subscript").has(lit_val(), field("slice", "tuple").has(m1)), field("elts", "subscript").has(lit_val(), field("slice", "tuple").has(m2)))).has(m1.start.is_(lt(m2.start))).emit(m2)

def arm7():
    m1 = field("slice", not_(["subscript", "tuple"]))
    m2 = field("elts", not_("subscript"), expression_key = m1.expression_key)
    return select.ast("subscript").has(lit_val(), field("slice", "tuple").has(field("elts", "subscript").has(lit_val(), m1), field("elts", "subscript").has(lit_val(), field("slice", "tuple").has(m2)))).has(m1.start.is_(lt(m2.start))).emit(m2)

def arm8():
    m1 = field("elts", not_("subscript"))
    m2 = field("slice", not_(["subscript", "tuple"]), expression_key = m1.expression_key)
    return select.ast("subscript").has(lit_val(), field("slice", "tuple").has(field("elts", "subscript").has(lit_val(), field("slice", "tuple").has(m1)), field("elts", "subscript").has(lit_val(), m2))).has(m1.start.is_(lt(m2.start))).emit(m2)

def arm9():
    m2 = contains(not_(["subscript", "tuple"]), outside = ["call", "list", "dict", "set"])
    return select.ast("subscript").has(
        lit_val(),
        field("slice", "subscript").has(
            lit_val(),
            m2,
            contains(not_(["subscript", "tuple"]), outside = ["call", "list", "dict", "set"], start = lt(m2.start), expression_key = m2.expression_key),
        ),
    ).emit(m2)

def arm10():
    m2 = contains(not_(["subscript", "tuple"]))
    m1 = field("elts", not_("subscript"), expression_key = m2.expression_key, start = lt(m2.start)).first()
    return select.ast("subscript").has(lit_val(), field("slice", "tuple").has(field("elts", "subscript").has(lit_val(), m2), m1)).emit(m2)

def arm11():
    m1 = contains(not_(["subscript", "tuple"]))
    m2 = field("elts", not_("subscript"), expression_key = m1.expression_key)
    return select.ast("subscript").has(lit_val(), field("slice", "tuple").has(field("elts", "subscript").has(lit_val(), m1), m2)).has(m1.start.is_(lt(m2.start))).emit(m2)

def arm12():
    m2 = contains(not_(["subscript", "tuple"]))
    return select.ast("subscript").has(
        lit_val(),
        field("slice", "tuple").has(
            field("elts", "subscript").has(lit_val(), m2),
            field("elts", "subscript").has(
                lit_val(),
                contains(not_(["subscript", "tuple"]), expression_key = m2.expression_key, start = lt(m2.start)),
            ).first(),
        ),
    ).emit(m2)

def unless_val_of(owner_kind):
    m = field("value")
    return select.ast("subscript").has(lit_val(), contains(owner_kind).has(m.first())).emit(m)

QUERY = query(
    [arm0(), arm1(), arm2(), arm3(), arm4(), arm5(), arm6(), arm7(), arm8(), arm9(), arm10(), arm11(), arm12()],
    unless = [unless_val_of("subscript"), unless_val_of("attribute")],
    suppress = suppress(["PYI062"]),
)
