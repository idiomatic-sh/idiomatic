def arm0(branch):
    a = field("lhs")
    l = field("op", ["l-angle", "lteq"])
    b = field("rhs", ["literal", "prefix-expr", "paren-expr"])
    x = field("lhs")
    r = field("op", ["l-angle", "lteq"])
    y = field("rhs", ["literal", "prefix-expr", "paren-expr"])
    base = select.ast("bin-expr", tag = "amp2").has(field("lhs", "bin-expr", through = ("paren-expr", "expr")).has(a, l, b), field("rhs", "bin-expr", through = ("paren-expr", "expr")).has(x, r, y)).no(parent("paren-expr")).has(a.expression_key.is_(x.expression_key), a.expression_pure.is_(1))
    if branch == 0:
        return base.has(b.numeric_order.is_(not_(y.numeric_order)))
    else:
        return base.has(b.numeric_order.is_(y.numeric_order), (((l.end - l.start) + r.end) - r.start).is_(lt(4)))

def arm1(branch):
    a = field("lhs")
    l = field("op", ["l-angle", "lteq"])
    b = field("rhs", ["literal", "prefix-expr", "paren-expr"])
    x = field("lhs")
    r = field("op", ["l-angle", "lteq"])
    y = field("rhs", ["literal", "prefix-expr", "paren-expr"])
    base = select.ast("paren-expr").has(field("expr", "bin-expr", through = ("paren-expr", "expr"), tag = "amp2").has(field("lhs", "bin-expr", through = ("paren-expr", "expr")).has(a, l, b), field("rhs", "bin-expr", through = ("paren-expr", "expr")).has(x, r, y))).no(parent("paren-expr")).has(a.expression_key.is_(x.expression_key), a.expression_pure.is_(1))
    if branch == 0:
        return base.has(b.numeric_order.is_(not_(y.numeric_order)))
    else:
        return base.has(b.numeric_order.is_(y.numeric_order), (((l.end - l.start) + r.end) - r.start).is_(lt(4)))

def arm2(branch):
    a = field("lhs")
    l = field("op", ["l-angle", "lteq"])
    b = field("rhs", ["literal", "prefix-expr", "paren-expr"])
    x = field("rhs")
    r = field("op", ["r-angle", "gteq"])
    y = field("lhs", ["literal", "prefix-expr", "paren-expr"])
    base = select.ast("bin-expr", tag = "amp2").has(field("lhs", "bin-expr", through = ("paren-expr", "expr")).has(a, l, b), field("rhs", "bin-expr", through = ("paren-expr", "expr")).has(x, r, y)).no(parent("paren-expr")).has(a.expression_key.is_(x.expression_key), a.expression_pure.is_(1))
    if branch == 0:
        return base.has(b.numeric_order.is_(not_(y.numeric_order)))
    else:
        return base.has(b.numeric_order.is_(y.numeric_order), (((l.end - l.start) + r.end) - r.start).is_(lt(4)))

def arm3(branch):
    a = field("lhs")
    l = field("op", ["l-angle", "lteq"])
    b = field("rhs", ["literal", "prefix-expr", "paren-expr"])
    x = field("rhs")
    r = field("op", ["r-angle", "gteq"])
    y = field("lhs", ["literal", "prefix-expr", "paren-expr"])
    base = select.ast("paren-expr").has(field("expr", "bin-expr", through = ("paren-expr", "expr"), tag = "amp2").has(field("lhs", "bin-expr", through = ("paren-expr", "expr")).has(a, l, b), field("rhs", "bin-expr", through = ("paren-expr", "expr")).has(x, r, y))).no(parent("paren-expr")).has(a.expression_key.is_(x.expression_key), a.expression_pure.is_(1))
    if branch == 0:
        return base.has(b.numeric_order.is_(not_(y.numeric_order)))
    else:
        return base.has(b.numeric_order.is_(y.numeric_order), (((l.end - l.start) + r.end) - r.start).is_(lt(4)))

def arm4(branch):
    a = field("rhs")
    l = field("op", ["r-angle", "gteq"])
    b = field("lhs", ["literal", "prefix-expr", "paren-expr"])
    x = field("lhs")
    r = field("op", ["l-angle", "lteq"])
    y = field("rhs", ["literal", "prefix-expr", "paren-expr"])
    base = select.ast("bin-expr", tag = "amp2").has(field("lhs", "bin-expr", through = ("paren-expr", "expr")).has(a, l, b), field("rhs", "bin-expr", through = ("paren-expr", "expr")).has(x, r, y)).no(parent("paren-expr")).has(a.expression_key.is_(x.expression_key), a.expression_pure.is_(1))
    if branch == 0:
        return base.has(b.numeric_order.is_(not_(y.numeric_order)))
    else:
        return base.has(b.numeric_order.is_(y.numeric_order), (((l.end - l.start) + r.end) - r.start).is_(lt(4)))

def arm5(branch):
    a = field("rhs")
    l = field("op", ["r-angle", "gteq"])
    b = field("lhs", ["literal", "prefix-expr", "paren-expr"])
    x = field("lhs")
    r = field("op", ["l-angle", "lteq"])
    y = field("rhs", ["literal", "prefix-expr", "paren-expr"])
    base = select.ast("paren-expr").has(field("expr", "bin-expr", through = ("paren-expr", "expr"), tag = "amp2").has(field("lhs", "bin-expr", through = ("paren-expr", "expr")).has(a, l, b), field("rhs", "bin-expr", through = ("paren-expr", "expr")).has(x, r, y))).no(parent("paren-expr")).has(a.expression_key.is_(x.expression_key), a.expression_pure.is_(1))
    if branch == 0:
        return base.has(b.numeric_order.is_(not_(y.numeric_order)))
    else:
        return base.has(b.numeric_order.is_(y.numeric_order), (((l.end - l.start) + r.end) - r.start).is_(lt(4)))

def arm6(branch):
    a = field("rhs")
    l = field("op", ["r-angle", "gteq"])
    b = field("lhs", ["literal", "prefix-expr", "paren-expr"])
    x = field("rhs")
    r = field("op", ["r-angle", "gteq"])
    y = field("lhs", ["literal", "prefix-expr", "paren-expr"])
    base = select.ast("bin-expr", tag = "amp2").has(field("lhs", "bin-expr", through = ("paren-expr", "expr")).has(a, l, b), field("rhs", "bin-expr", through = ("paren-expr", "expr")).has(x, r, y)).no(parent("paren-expr")).has(a.expression_key.is_(x.expression_key), a.expression_pure.is_(1))
    if branch == 0:
        return base.has(b.numeric_order.is_(not_(y.numeric_order)))
    else:
        return base.has(b.numeric_order.is_(y.numeric_order), (((l.end - l.start) + r.end) - r.start).is_(lt(4)))

def arm7(branch):
    a = field("rhs")
    l = field("op", ["r-angle", "gteq"])
    b = field("lhs", ["literal", "prefix-expr", "paren-expr"])
    x = field("rhs")
    r = field("op", ["r-angle", "gteq"])
    y = field("lhs", ["literal", "prefix-expr", "paren-expr"])
    base = select.ast("paren-expr").has(field("expr", "bin-expr", through = ("paren-expr", "expr"), tag = "amp2").has(field("lhs", "bin-expr", through = ("paren-expr", "expr")).has(a, l, b), field("rhs", "bin-expr", through = ("paren-expr", "expr")).has(x, r, y))).no(parent("paren-expr")).has(a.expression_key.is_(x.expression_key), a.expression_pure.is_(1))
    if branch == 0:
        return base.has(b.numeric_order.is_(not_(y.numeric_order)))
    else:
        return base.has(b.numeric_order.is_(y.numeric_order), (((l.end - l.start) + r.end) - r.start).is_(lt(4)))

def arm8(branch):
    a = field("lhs")
    l = field("op", ["r-angle", "gteq"])
    b = field("rhs", ["literal", "prefix-expr", "paren-expr"])
    x = field("lhs")
    r = field("op", ["r-angle", "gteq"])
    y = field("rhs", ["literal", "prefix-expr", "paren-expr"])
    base = select.ast("bin-expr", tag = "amp2").has(field("lhs", "bin-expr", through = ("paren-expr", "expr")).has(a, l, b), field("rhs", "bin-expr", through = ("paren-expr", "expr")).has(x, r, y)).no(parent("paren-expr")).has(a.expression_key.is_(x.expression_key), a.expression_pure.is_(1))
    if branch == 0:
        return base.has(b.numeric_order.is_(not_(y.numeric_order)))
    else:
        return base.has(b.numeric_order.is_(y.numeric_order), (((l.end - l.start) + r.end) - r.start).is_(lt(4)))

def arm9(branch):
    a = field("lhs")
    l = field("op", ["r-angle", "gteq"])
    b = field("rhs", ["literal", "prefix-expr", "paren-expr"])
    x = field("lhs")
    r = field("op", ["r-angle", "gteq"])
    y = field("rhs", ["literal", "prefix-expr", "paren-expr"])
    base = select.ast("paren-expr").has(field("expr", "bin-expr", through = ("paren-expr", "expr"), tag = "amp2").has(field("lhs", "bin-expr", through = ("paren-expr", "expr")).has(a, l, b), field("rhs", "bin-expr", through = ("paren-expr", "expr")).has(x, r, y))).no(parent("paren-expr")).has(a.expression_key.is_(x.expression_key), a.expression_pure.is_(1))
    if branch == 0:
        return base.has(b.numeric_order.is_(not_(y.numeric_order)))
    else:
        return base.has(b.numeric_order.is_(y.numeric_order), (((l.end - l.start) + r.end) - r.start).is_(lt(4)))

def arm10(branch):
    a = field("lhs")
    l = field("op", ["r-angle", "gteq"])
    b = field("rhs", ["literal", "prefix-expr", "paren-expr"])
    x = field("rhs")
    r = field("op", ["l-angle", "lteq"])
    y = field("lhs", ["literal", "prefix-expr", "paren-expr"])
    base = select.ast("bin-expr", tag = "amp2").has(field("lhs", "bin-expr", through = ("paren-expr", "expr")).has(a, l, b), field("rhs", "bin-expr", through = ("paren-expr", "expr")).has(x, r, y)).no(parent("paren-expr")).has(a.expression_key.is_(x.expression_key), a.expression_pure.is_(1))
    if branch == 0:
        return base.has(b.numeric_order.is_(not_(y.numeric_order)))
    else:
        return base.has(b.numeric_order.is_(y.numeric_order), (((l.end - l.start) + r.end) - r.start).is_(lt(4)))

def arm11(branch):
    a = field("lhs")
    l = field("op", ["r-angle", "gteq"])
    b = field("rhs", ["literal", "prefix-expr", "paren-expr"])
    x = field("rhs")
    r = field("op", ["l-angle", "lteq"])
    y = field("lhs", ["literal", "prefix-expr", "paren-expr"])
    base = select.ast("paren-expr").has(field("expr", "bin-expr", through = ("paren-expr", "expr"), tag = "amp2").has(field("lhs", "bin-expr", through = ("paren-expr", "expr")).has(a, l, b), field("rhs", "bin-expr", through = ("paren-expr", "expr")).has(x, r, y))).no(parent("paren-expr")).has(a.expression_key.is_(x.expression_key), a.expression_pure.is_(1))
    if branch == 0:
        return base.has(b.numeric_order.is_(not_(y.numeric_order)))
    else:
        return base.has(b.numeric_order.is_(y.numeric_order), (((l.end - l.start) + r.end) - r.start).is_(lt(4)))

def arm12(branch):
    a = field("rhs")
    l = field("op", ["l-angle", "lteq"])
    b = field("lhs", ["literal", "prefix-expr", "paren-expr"])
    x = field("lhs")
    r = field("op", ["r-angle", "gteq"])
    y = field("rhs", ["literal", "prefix-expr", "paren-expr"])
    base = select.ast("bin-expr", tag = "amp2").has(field("lhs", "bin-expr", through = ("paren-expr", "expr")).has(a, l, b), field("rhs", "bin-expr", through = ("paren-expr", "expr")).has(x, r, y)).no(parent("paren-expr")).has(a.expression_key.is_(x.expression_key), a.expression_pure.is_(1))
    if branch == 0:
        return base.has(b.numeric_order.is_(not_(y.numeric_order)))
    else:
        return base.has(b.numeric_order.is_(y.numeric_order), (((l.end - l.start) + r.end) - r.start).is_(lt(4)))

def arm13(branch):
    a = field("rhs")
    l = field("op", ["l-angle", "lteq"])
    b = field("lhs", ["literal", "prefix-expr", "paren-expr"])
    x = field("lhs")
    r = field("op", ["r-angle", "gteq"])
    y = field("rhs", ["literal", "prefix-expr", "paren-expr"])
    base = select.ast("paren-expr").has(field("expr", "bin-expr", through = ("paren-expr", "expr"), tag = "amp2").has(field("lhs", "bin-expr", through = ("paren-expr", "expr")).has(a, l, b), field("rhs", "bin-expr", through = ("paren-expr", "expr")).has(x, r, y))).no(parent("paren-expr")).has(a.expression_key.is_(x.expression_key), a.expression_pure.is_(1))
    if branch == 0:
        return base.has(b.numeric_order.is_(not_(y.numeric_order)))
    else:
        return base.has(b.numeric_order.is_(y.numeric_order), (((l.end - l.start) + r.end) - r.start).is_(lt(4)))

def arm14(branch):
    a = field("rhs")
    l = field("op", ["l-angle", "lteq"])
    b = field("lhs", ["literal", "prefix-expr", "paren-expr"])
    x = field("rhs")
    r = field("op", ["l-angle", "lteq"])
    y = field("lhs", ["literal", "prefix-expr", "paren-expr"])
    base = select.ast("bin-expr", tag = "amp2").has(field("lhs", "bin-expr", through = ("paren-expr", "expr")).has(a, l, b), field("rhs", "bin-expr", through = ("paren-expr", "expr")).has(x, r, y)).no(parent("paren-expr")).has(a.expression_key.is_(x.expression_key), a.expression_pure.is_(1))
    if branch == 0:
        return base.has(b.numeric_order.is_(not_(y.numeric_order)))
    else:
        return base.has(b.numeric_order.is_(y.numeric_order), (((l.end - l.start) + r.end) - r.start).is_(lt(4)))

def arm15(branch):
    a = field("rhs")
    l = field("op", ["l-angle", "lteq"])
    b = field("lhs", ["literal", "prefix-expr", "paren-expr"])
    x = field("rhs")
    r = field("op", ["l-angle", "lteq"])
    y = field("lhs", ["literal", "prefix-expr", "paren-expr"])
    base = select.ast("paren-expr").has(field("expr", "bin-expr", through = ("paren-expr", "expr"), tag = "amp2").has(field("lhs", "bin-expr", through = ("paren-expr", "expr")).has(a, l, b), field("rhs", "bin-expr", through = ("paren-expr", "expr")).has(x, r, y))).no(parent("paren-expr")).has(a.expression_key.is_(x.expression_key), a.expression_pure.is_(1))
    if branch == 0:
        return base.has(b.numeric_order.is_(not_(y.numeric_order)))
    else:
        return base.has(b.numeric_order.is_(y.numeric_order), (((l.end - l.start) + r.end) - r.start).is_(lt(4)))

QUERY = query(
    [arm0(branch) for branch in range(2)] + [arm1(branch) for branch in range(2)] + [arm2(branch) for branch in range(2)] + [arm3(branch) for branch in range(2)] + [arm4(branch) for branch in range(2)] + [arm5(branch) for branch in range(2)] + [arm6(branch) for branch in range(2)] + [arm7(branch) for branch in range(2)] + [arm8(branch) for branch in range(2)] + [arm9(branch) for branch in range(2)] + [arm10(branch) for branch in range(2)] + [arm11(branch) for branch in range(2)] + [arm12(branch) for branch in range(2)] + [arm13(branch) for branch in range(2)] + [arm14(branch) for branch in range(2)] + [arm15(branch) for branch in range(2)],
    suppress = suppress_scoped("clippy::redundant_comparisons,clippy::correctness,clippy::all"),
)
