load("typescript/oxlint/eslint-directives.star", "suppress")

def arm0():
    a = field("left")
    b = field("right")
    return select.ast("binary-expression", op = ["<", "<=", ">", ">="]).has(a, b).has(a.expression_pure.is_(1), a.expression_key.is_(b.expression_key))

def arm1():
    n = field("left")
    m = field("right")
    return select.ast("logical-expression", starts_with = not_("("), op = ["&&", "||"]).has(n, m).has(n.expression_pure.is_(1), n.expression_key.is_(m.expression_key)).emit(n)

def arm2():
    n = field("left")
    m = field("expression")
    return select.ast("logical-expression", starts_with = not_("("), op = ["&&", "||"]).has(n, field("right", ["ts-as-expression", "ts-type-assertion", "ts-satisfies-expression", "ts-non-null-expression"]).has(m)).has(n.expression_pure.is_(1), n.expression_key.is_(m.expression_key)).emit(n)

def arm3():
    n = field("left", ["ts-as-expression", "ts-type-assertion", "ts-satisfies-expression", "ts-non-null-expression"])
    linner = field("expression")
    m = field("right")
    return select.ast("logical-expression", starts_with = not_("("), op = ["&&", "||"]).has(n.has(linner), m).has(linner.expression_pure.is_(1), linner.expression_key.is_(m.expression_key)).emit(n)

def arm4(branch):
    n = field("left", "binary-expression", op = ["==", "!=", "===", "!=="])
    a = field("left")
    b = field("right")
    m = field("right", "binary-expression", op = ["==", "!=", "===", "!=="])
    c = field("left")
    d = field("right")
    base = select.ast("logical-expression", starts_with = not_("("), op = ["&&", "||"]).has(n.has(a, b), m.has(c, d)).has(n.op.is_(not_(m.op)), n.expression_pure.is_(1))
    if branch == 0:
        return base.has(n.op.is_("=="), m.op.is_("!="), a.expression_key.is_(c.expression_key), b.expression_key.is_(d.expression_key)).emit(n)
    elif branch == 1:
        return base.has(n.op.is_("=="), m.op.is_("!="), a.expression_key.is_(d.expression_key), b.expression_key.is_(c.expression_key)).emit(n)
    elif branch == 2:
        return base.has(n.op.is_("!="), m.op.is_("=="), a.expression_key.is_(c.expression_key), b.expression_key.is_(d.expression_key)).emit(n)
    elif branch == 3:
        return base.has(n.op.is_("!="), m.op.is_("=="), a.expression_key.is_(d.expression_key), b.expression_key.is_(c.expression_key)).emit(n)
    elif branch == 4:
        return base.has(n.op.is_("==="), m.op.is_("!=="), a.expression_key.is_(c.expression_key), b.expression_key.is_(d.expression_key)).emit(n)
    elif branch == 5:
        return base.has(n.op.is_("==="), m.op.is_("!=="), a.expression_key.is_(d.expression_key), b.expression_key.is_(c.expression_key)).emit(n)
    elif branch == 6:
        return base.has(n.op.is_("!=="), m.op.is_("==="), a.expression_key.is_(c.expression_key), b.expression_key.is_(d.expression_key)).emit(n)
    else:
        return base.has(n.op.is_("!=="), m.op.is_("==="), a.expression_key.is_(d.expression_key), b.expression_key.is_(c.expression_key)).emit(n)

def arm5():
    n = field("left")
    m = field("right")
    lp = child("punctuator", text = "(")
    rp = child("punctuator", text = ")")
    return select.ast("logical-expression", starts_with = "(", op = ["&&", "||"]).has(n, m, lp.no(after()).first(), rp.first()).has(n.expression_key.is_(m.expression_key), n.expression_pure.is_(1)).emit(lp).span(lp, rp)

def arm6(branch):
    n = field("left", "binary-expression", op = ["==", "!=", "===", "!=="])
    a = field("left")
    b = field("right")
    m = field("right", "binary-expression", op = ["==", "!=", "===", "!=="])
    c = field("left")
    d = field("right")
    lp = child("punctuator", text = "(")
    rp = child("punctuator", text = ")")
    base = select.ast("logical-expression", starts_with = "(", op = ["&&", "||"]).has(n.has(a, b), m.has(c, d), lp.no(after()).first(), rp.first()).has(n.op.is_(not_(m.op)), n.expression_pure.is_(1))
    if branch == 0:
        return base.has(n.op.is_("=="), m.op.is_("!="), a.expression_key.is_(c.expression_key), b.expression_key.is_(d.expression_key)).emit(lp).span(lp, rp)
    elif branch == 1:
        return base.has(n.op.is_("=="), m.op.is_("!="), a.expression_key.is_(d.expression_key), b.expression_key.is_(c.expression_key)).emit(lp).span(lp, rp)
    elif branch == 2:
        return base.has(n.op.is_("!="), m.op.is_("=="), a.expression_key.is_(c.expression_key), b.expression_key.is_(d.expression_key)).emit(lp).span(lp, rp)
    elif branch == 3:
        return base.has(n.op.is_("!="), m.op.is_("=="), a.expression_key.is_(d.expression_key), b.expression_key.is_(c.expression_key)).emit(lp).span(lp, rp)
    elif branch == 4:
        return base.has(n.op.is_("==="), m.op.is_("!=="), a.expression_key.is_(c.expression_key), b.expression_key.is_(d.expression_key)).emit(lp).span(lp, rp)
    elif branch == 5:
        return base.has(n.op.is_("==="), m.op.is_("!=="), a.expression_key.is_(d.expression_key), b.expression_key.is_(c.expression_key)).emit(lp).span(lp, rp)
    elif branch == 6:
        return base.has(n.op.is_("!=="), m.op.is_("==="), a.expression_key.is_(c.expression_key), b.expression_key.is_(d.expression_key)).emit(lp).span(lp, rp)
    else:
        return base.has(n.op.is_("!=="), m.op.is_("==="), a.expression_key.is_(d.expression_key), b.expression_key.is_(c.expression_key)).emit(lp).span(lp, rp)

def arm7(branch):
    n = field("left", "binary-expression", through = ("logical-expression", "left"), op = [">", ">="])
    a = field("left", not_("literal"))
    l = field("right", "literal", ends_with = not_("n"))
    m = field("right", "binary-expression", op = [">", ">="])
    b = field("left", not_("literal"))
    r = field("right", "literal", ends_with = not_("n"))
    base = select.ast("logical-expression", op = "&&").has(n.has(a, l).no(field("left").has(prior("punctuator", text = "("))), m.has(b, r).no(field("left").has(prior("punctuator", text = "(")))).has(a.expression_key.is_(b.expression_key), a.expression_pure.is_(1))
    if branch == 0:
        return base.has(l.numeric_value.is_(gt(r.numeric_value))).emit(n).keyed(m)
    else:
        return base.has(l.numeric_value.is_(r.numeric_value), n.op.is_(">")).emit(n).keyed(m)

def arm8(branch):
    n = field("left", "binary-expression", through = ("logical-expression", "left"), op = [">", ">="])
    a = field("left", not_("literal"))
    l = field("right", "literal", ends_with = not_("n"))
    m = field("right", "binary-expression", op = [">", ">="])
    b = field("left", not_("literal"))
    r = field("right", "literal", ends_with = not_("n"))
    base = select.ast("logical-expression", op = "&&").has(n.has(a, l).no(field("left").has(prior("punctuator", text = "("))), m.has(b, r).no(field("left").has(prior("punctuator", text = "(")))).has(a.expression_key.is_(b.expression_key), a.expression_pure.is_(1))
    if branch == 0:
        return base.has(l.numeric_value.is_(lt(r.numeric_value))).emit(m).keyed(n)
    else:
        return base.has(l.numeric_value.is_(r.numeric_value), n.op.is_(">="), m.op.is_(">")).emit(m).keyed(n)

def arm9(branch):
    n = field("right", "binary-expression", op = [">", ">="])
    a = field("left", not_("literal"))
    l = field("right", "literal", ends_with = not_("n"))
    m = field("right", "binary-expression", op = [">", ">="])
    b = field("left", not_("literal"))
    r = field("right", "literal", ends_with = not_("n"))
    base = select.ast("logical-expression", op = "&&").has(field("left", "logical-expression", through = ("logical-expression", "left")).has(n.has(a, l).no(field("left").has(prior("punctuator", text = "(")))), m.has(b, r).no(field("left").has(prior("punctuator", text = "(")))).has(a.expression_key.is_(b.expression_key), a.expression_pure.is_(1))
    if branch == 0:
        return base.has(l.numeric_value.is_(gt(r.numeric_value))).emit(n).keyed(m)
    else:
        return base.has(l.numeric_value.is_(r.numeric_value), n.op.is_(">")).emit(n).keyed(m)

def arm10(branch):
    n = field("right", "binary-expression", op = [">", ">="])
    a = field("left", not_("literal"))
    l = field("right", "literal", ends_with = not_("n"))
    m = field("right", "binary-expression", op = [">", ">="])
    b = field("left", not_("literal"))
    r = field("right", "literal", ends_with = not_("n"))
    base = select.ast("logical-expression", op = "&&").has(field("left", "logical-expression", through = ("logical-expression", "left")).has(n.has(a, l).no(field("left").has(prior("punctuator", text = "(")))), m.has(b, r).no(field("left").has(prior("punctuator", text = "(")))).has(a.expression_key.is_(b.expression_key), a.expression_pure.is_(1))
    if branch == 0:
        return base.has(l.numeric_value.is_(lt(r.numeric_value))).emit(m).keyed(n)
    else:
        return base.has(l.numeric_value.is_(r.numeric_value), n.op.is_(">="), m.op.is_(">")).emit(m).keyed(n)

def arm11(branch):
    n = field("left", "binary-expression", through = ("logical-expression", "left"), op = [">", ">="])
    a = field("left", not_("literal"))
    l = field("right", "literal", ends_with = not_("n"))
    m = field("right", "binary-expression", op = ["<", "<="])
    b = field("left", not_("literal"))
    r = field("right", "literal", ends_with = not_("n"))
    base = select.ast("logical-expression", op = "&&").has(n.has(a, l).no(field("left").has(prior("punctuator", text = "("))), m.has(b, r).no(field("left").has(prior("punctuator", text = "(")))).has(a.expression_key.is_(b.expression_key), a.expression_pure.is_(1))
    if branch == 0:
        return base.has(l.numeric_value.is_(gt(r.numeric_value))).emit(n).keyed(m)
    elif branch == 1:
        return base.has(l.numeric_value.is_(r.numeric_value), n.op.is_(">")).emit(n).keyed(m)
    else:
        return base.has(l.numeric_value.is_(r.numeric_value), m.op.is_("<")).emit(n).keyed(m)

def arm12(branch):
    n = field("right", "binary-expression", op = [">", ">="])
    a = field("left", not_("literal"))
    l = field("right", "literal", ends_with = not_("n"))
    m = field("right", "binary-expression", op = ["<", "<="])
    b = field("left", not_("literal"))
    r = field("right", "literal", ends_with = not_("n"))
    base = select.ast("logical-expression", op = "&&").has(field("left", "logical-expression", through = ("logical-expression", "left")).has(n.has(a, l).no(field("left").has(prior("punctuator", text = "(")))), m.has(b, r).no(field("left").has(prior("punctuator", text = "(")))).has(a.expression_key.is_(b.expression_key), a.expression_pure.is_(1))
    if branch == 0:
        return base.has(l.numeric_value.is_(gt(r.numeric_value))).emit(n).keyed(m)
    elif branch == 1:
        return base.has(l.numeric_value.is_(r.numeric_value), n.op.is_(">")).emit(n).keyed(m)
    else:
        return base.has(l.numeric_value.is_(r.numeric_value), m.op.is_("<")).emit(n).keyed(m)

def arm13():
    n = field("left", "binary-expression", op = ["<", "<="])
    a = field("right", not_("literal"))
    l = field("left", "literal", ends_with = not_("n"))
    m = field("right", "binary-expression", op = ["<", "<="])
    b = field("left", not_("literal"))
    r = field("right", "literal", ends_with = not_("n"))
    return select.ast("logical-expression", op = "&&").has(n.has(a, l), m.has(b, r).no(field("left").has(prior("punctuator", text = "(")))).has(a.expression_key.is_(b.expression_key), a.expression_pure.is_(1), l.numeric_value.is_(gt(r.numeric_value))).emit(n).keyed(m)

def arm14():
    n = field("left", "binary-expression", op = [">", ">="])
    a = field("left", not_("literal"))
    l = field("right", "literal", ends_with = not_("n"))
    m = field("right", "binary-expression", op = [">", ">="])
    b = field("right", not_("literal"))
    r = field("left", "literal", ends_with = not_("n"))
    return select.ast("logical-expression", op = "&&").has(n.has(a, l).no(field("left").has(prior("punctuator", text = "("))), m.has(b, r)).has(a.expression_key.is_(b.expression_key), a.expression_pure.is_(1), l.numeric_value.is_(gt(r.numeric_value))).emit(n).keyed(m)

def arm15():
    n = field("left", "binary-expression", op = ["<", "<="])
    a = field("right", not_("literal"))
    l = field("left", "literal", ends_with = not_("n"))
    m = field("right", "binary-expression", op = [">", ">="])
    b = field("right", not_("literal"))
    r = field("left", "literal", ends_with = not_("n"))
    return select.ast("logical-expression", op = "&&").has(n.has(a, l), m.has(b, r)).has(a.expression_key.is_(b.expression_key), a.expression_pure.is_(1), l.numeric_value.is_(gt(r.numeric_value))).emit(n).keyed(m)

def arm16(branch):
    n = field("left", "binary-expression", through = ("logical-expression", "left"), op = ["<", "<="])
    a = field("left", not_("literal"))
    l = field("right", "literal", ends_with = not_("n"))
    m = field("right", "binary-expression", op = [">", ">="])
    b = field("left", not_("literal"))
    r = field("right", "literal", ends_with = not_("n"))
    base = select.ast("logical-expression", op = "&&").has(n.has(a, l).no(field("left").has(prior("punctuator", text = "("))), m.has(b, r).no(field("left").has(prior("punctuator", text = "(")))).has(a.expression_key.is_(b.expression_key), a.expression_pure.is_(1))
    if branch == 0:
        return base.has(l.numeric_value.is_(lt(r.numeric_value))).emit(n).keyed(m)
    elif branch == 1:
        return base.has(l.numeric_value.is_(r.numeric_value), n.op.is_("<")).emit(n).keyed(m)
    else:
        return base.has(l.numeric_value.is_(r.numeric_value), m.op.is_(">")).emit(n).keyed(m)

def arm17(branch):
    n = field("right", "binary-expression", op = ["<", "<="])
    a = field("left", not_("literal"))
    l = field("right", "literal", ends_with = not_("n"))
    m = field("right", "binary-expression", op = [">", ">="])
    b = field("left", not_("literal"))
    r = field("right", "literal", ends_with = not_("n"))
    base = select.ast("logical-expression", op = "&&").has(field("left", "logical-expression", through = ("logical-expression", "left")).has(n.has(a, l).no(field("left").has(prior("punctuator", text = "(")))), m.has(b, r).no(field("left").has(prior("punctuator", text = "(")))).has(a.expression_key.is_(b.expression_key), a.expression_pure.is_(1))
    if branch == 0:
        return base.has(l.numeric_value.is_(lt(r.numeric_value))).emit(n).keyed(m)
    elif branch == 1:
        return base.has(l.numeric_value.is_(r.numeric_value), n.op.is_("<")).emit(n).keyed(m)
    else:
        return base.has(l.numeric_value.is_(r.numeric_value), m.op.is_(">")).emit(n).keyed(m)

def arm18():
    n = field("left", "binary-expression", op = [">", ">="])
    a = field("right", not_("literal"))
    l = field("left", "literal", ends_with = not_("n"))
    m = field("right", "binary-expression", op = [">", ">="])
    b = field("left", not_("literal"))
    r = field("right", "literal", ends_with = not_("n"))
    return select.ast("logical-expression", op = "&&").has(n.has(a, l), m.has(b, r).no(field("left").has(prior("punctuator", text = "(")))).has(a.expression_key.is_(b.expression_key), a.expression_pure.is_(1), l.numeric_value.is_(lt(r.numeric_value))).emit(n).keyed(m)

def arm19():
    n = field("left", "binary-expression", op = ["<", "<="])
    a = field("left", not_("literal"))
    l = field("right", "literal", ends_with = not_("n"))
    m = field("right", "binary-expression", op = ["<", "<="])
    b = field("right", not_("literal"))
    r = field("left", "literal", ends_with = not_("n"))
    return select.ast("logical-expression", op = "&&").has(n.has(a, l).no(field("left").has(prior("punctuator", text = "("))), m.has(b, r)).has(a.expression_key.is_(b.expression_key), a.expression_pure.is_(1), l.numeric_value.is_(lt(r.numeric_value))).emit(n).keyed(m)

def arm20():
    n = field("left", "binary-expression", op = [">", ">="])
    a = field("right", not_("literal"))
    l = field("left", "literal", ends_with = not_("n"))
    m = field("right", "binary-expression", op = ["<", "<="])
    b = field("right", not_("literal"))
    r = field("left", "literal", ends_with = not_("n"))
    return select.ast("logical-expression", op = "&&").has(n.has(a, l), m.has(b, r)).has(a.expression_key.is_(b.expression_key), a.expression_pure.is_(1), l.numeric_value.is_(lt(r.numeric_value))).emit(n).keyed(m)

def arm21(branch):
    n = field("left", "binary-expression", through = ("logical-expression", "left"), op = ["<", "<="])
    a = field("left", not_("literal"))
    l = field("right", "literal", ends_with = not_("n"))
    m = field("right", "binary-expression", op = ["<", "<="])
    b = field("left", not_("literal"))
    r = field("right", "literal", ends_with = not_("n"))
    base = select.ast("logical-expression", op = "&&").has(n.has(a, l).no(field("left").has(prior("punctuator", text = "("))), m.has(b, r).no(field("left").has(prior("punctuator", text = "(")))).has(a.expression_key.is_(b.expression_key), a.expression_pure.is_(1))
    if branch == 0:
        return base.has(l.numeric_value.is_(lt(r.numeric_value))).emit(n).keyed(m)
    else:
        return base.has(l.numeric_value.is_(r.numeric_value), n.op.is_("<")).emit(n).keyed(m)

def arm22(branch):
    n = field("left", "binary-expression", through = ("logical-expression", "left"), op = ["<", "<="])
    a = field("left", not_("literal"))
    l = field("right", "literal", ends_with = not_("n"))
    m = field("right", "binary-expression", op = ["<", "<="])
    b = field("left", not_("literal"))
    r = field("right", "literal", ends_with = not_("n"))
    base = select.ast("logical-expression", op = "&&").has(n.has(a, l).no(field("left").has(prior("punctuator", text = "("))), m.has(b, r).no(field("left").has(prior("punctuator", text = "(")))).has(a.expression_key.is_(b.expression_key), a.expression_pure.is_(1))
    if branch == 0:
        return base.has(l.numeric_value.is_(gt(r.numeric_value))).emit(m).keyed(n)
    else:
        return base.has(l.numeric_value.is_(r.numeric_value), n.op.is_("<="), m.op.is_("<")).emit(m).keyed(n)

def arm23(branch):
    n = field("right", "binary-expression", op = ["<", "<="])
    a = field("left", not_("literal"))
    l = field("right", "literal", ends_with = not_("n"))
    m = field("right", "binary-expression", op = ["<", "<="])
    b = field("left", not_("literal"))
    r = field("right", "literal", ends_with = not_("n"))
    base = select.ast("logical-expression", op = "&&").has(field("left", "logical-expression", through = ("logical-expression", "left")).has(n.has(a, l).no(field("left").has(prior("punctuator", text = "(")))), m.has(b, r).no(field("left").has(prior("punctuator", text = "(")))).has(a.expression_key.is_(b.expression_key), a.expression_pure.is_(1))
    if branch == 0:
        return base.has(l.numeric_value.is_(lt(r.numeric_value))).emit(n).keyed(m)
    else:
        return base.has(l.numeric_value.is_(r.numeric_value), n.op.is_("<")).emit(n).keyed(m)

def arm24(branch):
    n = field("right", "binary-expression", op = ["<", "<="])
    a = field("left", not_("literal"))
    l = field("right", "literal", ends_with = not_("n"))
    m = field("right", "binary-expression", op = ["<", "<="])
    b = field("left", not_("literal"))
    r = field("right", "literal", ends_with = not_("n"))
    base = select.ast("logical-expression", op = "&&").has(field("left", "logical-expression", through = ("logical-expression", "left")).has(n.has(a, l).no(field("left").has(prior("punctuator", text = "(")))), m.has(b, r).no(field("left").has(prior("punctuator", text = "(")))).has(a.expression_key.is_(b.expression_key), a.expression_pure.is_(1))
    if branch == 0:
        return base.has(l.numeric_value.is_(gt(r.numeric_value))).emit(m).keyed(n)
    else:
        return base.has(l.numeric_value.is_(r.numeric_value), n.op.is_("<="), m.op.is_("<")).emit(m).keyed(n)

def arm25(branch):
    bnd = field("left", "binary-expression", through = ("logical-expression", "left"), op = ["<", "<=", ">", ">="])
    ref = field("left", not_("literal"))
    val = field("right", "literal")
    n = field("right", "binary-expression", op = ["<", "<=", ">", ">="])
    m = field("right", "binary-expression", op = ["<", "<=", ">", ">="])
    lastRef = field("left", not_("literal"))
    lastVal = field("right", "literal")
    base = select.ast("logical-expression", op = "&&").has(field("left", "logical-expression", through = ("logical-expression", "left")).has(bnd.has(ref, val.has(child("numeric"))), n), m.has(lastRef, lastVal.has(child("numeric"))))
    if branch == 0:
        return base.has(ref.expression_key.is_(not_(lastRef.expression_key))).emit(n).keyed(m)
    else:
        return base.has(val.numeric_value.is_(lastVal.numeric_value), bnd.op.is_(["<=", ">="]), m.op.is_(["<=", ">="])).emit(n).keyed(m)

def arm26(branch):
    bnd = field("left", "binary-expression", through = ("logical-expression", "left"), op = ["<", "<=", ">", ">="])
    ref = field("left", not_("literal"))
    val = field("right", "literal")
    n = field("right", "binary-expression", op = ["<", "<=", ">", ">="])
    m = field("right", "binary-expression", op = ["<", "<=", ">", ">="])
    lastRef = field("left", not_("literal"))
    lastVal = field("right", "literal")
    base = select.ast("logical-expression", op = "&&").has(field("left", "logical-expression", through = ("logical-expression", "left")).has(bnd.has(ref, val.has(child("numeric"))), n), m.has(lastRef, lastVal.has(child("numeric"))))
    if branch == 0:
        return base.has(ref.expression_key.is_(not_(lastRef.expression_key))).emit(m).keyed(n)
    else:
        return base.has(val.numeric_value.is_(lastVal.numeric_value), bnd.op.is_(["<=", ">="]), m.op.is_(["<=", ">="])).emit(m).keyed(n)

QUERY = query(
    [arm0(), arm1(), arm2(), arm3()] + [arm4(branch) for branch in range(8)] + [arm5()] + [arm6(branch) for branch in range(8)] + [arm7(branch) for branch in range(2)] + [arm8(branch) for branch in range(2)] + [arm9(branch) for branch in range(2)] + [arm10(branch) for branch in range(2)] + [arm11(branch) for branch in range(3)] + [arm12(branch) for branch in range(3)] + [arm13(), arm14(), arm15()] + [arm16(branch) for branch in range(3)] + [arm17(branch) for branch in range(3)] + [arm18(), arm19(), arm20()] + [arm21(branch) for branch in range(2)] + [arm22(branch) for branch in range(2)] + [arm23(branch) for branch in range(2)] + [arm24(branch) for branch in range(2)],
    unless = [arm25(branch) for branch in range(2)] + [arm26(branch) for branch in range(2)],
    suppress = suppress(["const-comparisons"]),
)
