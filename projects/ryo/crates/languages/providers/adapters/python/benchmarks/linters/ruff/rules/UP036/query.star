load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    l = field("left", ["attribute", "name"])
    e0 = field("elts", "constant")
    return select.ast("compare", tag = ["less", "lessequal", "greater", "greaterequal"]).has(parent("if"), l, field("comparators", "tuple").has(e0).no(field("elts", not_("constant"))).count(field("elts"), 1)).count(field("comparators"), 1).has(l.qualified_name.is_("sys.version_info"), e0.numeric_value.is_(ge(0)), e0.numeric_value.is_(le(3)))

def arm1():
    l = field("left", ["attribute", "name"])
    e0 = field("elts", "constant")
    return select.ast("compare", tag = ["less", "lessequal", "greater", "greaterequal"]).has(parent("elif-else-clause"), l, field("comparators", "tuple").has(e0).no(field("elts", not_("constant"))).count(field("elts"), 1)).count(field("comparators"), 1).has(l.qualified_name.is_("sys.version_info"), e0.numeric_value.is_(ge(0)), e0.numeric_value.is_(le(3)))

def arm2():
    l = field("value", ["attribute", "name"])
    e0 = field("elts", "constant")
    return select.ast("compare", tag = ["less", "lessequal", "greater", "greaterequal"]).has(parent("if"), field("left", "subscript").has(l.first()), field("comparators", "tuple").has(e0).no(field("elts", not_("constant"))).count(field("elts"), 1)).count(field("comparators"), 1).has(l.qualified_name.is_("sys.version_info"), e0.numeric_value.is_(ge(0)), e0.numeric_value.is_(le(3)))

def arm3(branch):
    cmp = select.ast("compare", tag = ["less", "lessequal", "greater", "greaterequal"])
    l = field("left", ["attribute", "name"])
    e0 = field("elts", "constant")
    e1 = field("elts", "constant")
    base = cmp.has(parent("if"), l, field("comparators", "tuple").has(e0.first(), e1.last()).no(field("elts", not_("constant"))).count(field("elts"), 2)).count(field("comparators"), 1).has(l.qualified_name.is_("sys.version_info"), e0.field_index.is_(0), e1.field_index.is_(1))
    if branch == 0:
        return base.has(e0.numeric_value.is_(ge(0)), e0.numeric_value.is_(le(2)))
    elif branch == 1:
        return base.has(e0.numeric_value.is_(3), e1.numeric_value.is_(ge(0)), e1.numeric_value.is_(lt(10)))
    else:
        return base.has(e0.numeric_value.is_(3), e1.numeric_value.is_(10), cmp.op.is_(["<", ">="]))

def arm4(branch):
    cmp = select.ast("compare", tag = ["less", "lessequal", "greater", "greaterequal"])
    l = field("left", ["attribute", "name"])
    e0 = field("elts", "constant")
    e1 = field("elts", "constant")
    base = cmp.has(parent("elif-else-clause"), l, field("comparators", "tuple").has(e0.first(), e1.last()).no(field("elts", not_("constant"))).count(field("elts"), 2)).count(field("comparators"), 1).has(l.qualified_name.is_("sys.version_info"), e0.field_index.is_(0), e1.field_index.is_(1))
    if branch == 0:
        return base.has(e0.numeric_value.is_(ge(0)), e0.numeric_value.is_(le(2)))
    elif branch == 1:
        return base.has(e0.numeric_value.is_(3), e1.numeric_value.is_(ge(0)), e1.numeric_value.is_(lt(10)))
    else:
        return base.has(e0.numeric_value.is_(3), e1.numeric_value.is_(10), cmp.op.is_(["<", ">="]))

def arm5(branch):
    cmp = select.ast("compare", tag = ["less", "lessequal", "greater", "greaterequal"])
    l = field("value", ["attribute", "name"])
    e0 = field("elts", "constant")
    e1 = field("elts", "constant")
    base = cmp.has(parent("if"), field("left", "subscript").has(l.first()), field("comparators", "tuple").has(e0.first(), e1.last()).no(field("elts", not_("constant"))).count(field("elts"), 2)).count(field("comparators"), 1).has(l.qualified_name.is_("sys.version_info"), e0.field_index.is_(0), e1.field_index.is_(1))
    if branch == 0:
        return base.has(e0.numeric_value.is_(ge(0)), e0.numeric_value.is_(le(2)))
    elif branch == 1:
        return base.has(e0.numeric_value.is_(3), e1.numeric_value.is_(ge(0)), e1.numeric_value.is_(lt(10)))
    else:
        return base.has(e0.numeric_value.is_(3), e1.numeric_value.is_(10), cmp.op.is_(["<", ">="]))

def arm6(branch):
    cmp = select.ast("compare", tag = ["less", "lessequal", "greater", "greaterequal"])
    l = field("left", ["attribute", "name"])
    e0 = field("elts", "constant")
    e1 = field("elts", "constant")
    e2 = field("elts", "constant")
    base = cmp.has(parent("if"), l, field("comparators", "tuple").has(e0.first(), e1, e2.last()).no(field("elts", not_("constant"))).count(field("elts"), 3)).count(field("comparators"), 1).has(l.qualified_name.is_("sys.version_info"), e0.field_index.is_(0), e1.field_index.is_(1), e2.field_index.is_(2))
    if branch == 0:
        return base.has(e0.numeric_value.is_(ge(0)), e0.numeric_value.is_(le(2)))
    elif branch == 1:
        return base.has(e0.numeric_value.is_(3), e1.numeric_value.is_(ge(0)), e1.numeric_value.is_(lt(10)), e2.numeric_value.is_(ge(0)), e2.numeric_value.is_(le(255)))
    else:
        return base.has(e0.numeric_value.is_(3), e1.numeric_value.is_(10), e2.numeric_value.is_(0), cmp.op.is_(["<", ">="]))

def arm7(branch):
    cmp = select.ast("compare", tag = ["less", "lessequal", "greater", "greaterequal"])
    l = field("value", ["attribute", "name"])
    e0 = field("elts", "constant")
    e1 = field("elts", "constant")
    e2 = field("elts", "constant")
    base = cmp.has(parent("if"), field("left", "subscript").has(l.first()), field("comparators", "tuple").has(e0.first(), e1, e2.last()).no(field("elts", not_("constant"))).count(field("elts"), 3)).count(field("comparators"), 1).has(l.qualified_name.is_("sys.version_info"), e0.field_index.is_(0), e1.field_index.is_(1), e2.field_index.is_(2))
    if branch == 0:
        return base.has(e0.numeric_value.is_(ge(0)), e0.numeric_value.is_(le(2)))
    elif branch == 1:
        return base.has(e0.numeric_value.is_(3), e1.numeric_value.is_(ge(0)), e1.numeric_value.is_(lt(10)), e2.numeric_value.is_(ge(0)), e2.numeric_value.is_(le(255)))
    else:
        return base.has(e0.numeric_value.is_(3), e1.numeric_value.is_(10), e2.numeric_value.is_(0), cmp.op.is_(["<", ">="]))

def arm8(branch):
    l = field("left", ["attribute", "name"])
    r = field("comparators", "constant")
    base = select.ast("compare", tag = ["eqequal", "notequal", "less", "lessequal", "greater", "greaterequal"]).has(parent("if"), l, r).count(field("comparators"), 1).has(l.qualified_name.is_("sys.version_info.major"))
    if branch == 0:
        return base.has(r.numeric_value.is_(2))
    else:
        return base.has(r.numeric_value.is_(3))

def arm9(branch):
    l = field("value", ["attribute", "name"])
    idx = field("slice", "constant")
    r = field("comparators", "constant")
    base = select.ast("compare", tag = ["eqequal", "notequal", "less", "lessequal", "greater", "greaterequal"]).has(parent("if"), field("left", "subscript").has(l.first(), idx), r).count(field("comparators"), 1).has(l.qualified_name.is_("sys.version_info"), idx.numeric_value.is_(0))
    if branch == 0:
        return base.has(r.numeric_value.is_(2))
    else:
        return base.has(r.numeric_value.is_(3))

def arm10(branch):
    l = field("left", ["attribute", "name"])
    r = field("comparators", "constant")
    base = select.ast("compare", tag = ["eqequal", "notequal"]).has(parent("if"), l, r).count(field("comparators"), 1).has(l.qualified_name.is_("sys.version_info"))
    if branch == 0:
        return base.has(r.numeric_value.is_(2))
    else:
        return base.has(r.numeric_value.is_(3))

def arm11():
    l = field("left", ["attribute", "name"])
    t = field("comparators", "tuple")
    e0 = field("elts", "constant")
    return select.ast("compare", tag = ["less", "lessequal", "greater", "greaterequal"]).has(parent("if"), l, t.has(e0).no(field("elts", not_("constant")))).count(field("comparators"), 1).has(l.qualified_name.is_("sys.version_info"), e0.field_index.is_(0), e0.numeric_value.is_(ge(256))).emit(t)

def arm12():
    l = field("left", ["attribute", "name"])
    t = field("comparators", "tuple")
    e0 = field("elts", "constant")
    e1 = before("constant")
    return select.ast("compare", tag = ["less", "lessequal", "greater", "greaterequal"]).has(parent("if"), l, t.has(e0.has(e1.first()).first()).no(field("elts", not_("constant")))).count(field("comparators"), 1).has(l.qualified_name.is_("sys.version_info"), e0.field_index.is_(0), e0.numeric_value.is_(3), e1.field_index.is_(1), e1.numeric_value.is_(ge(256))).emit(t)

def arm13():
    l = field("left", ["attribute", "name"])
    t = field("comparators", "tuple")
    e0 = field("elts", "constant")
    e1 = field("elts", "constant")
    e2 = before("constant")
    return select.ast("compare", tag = ["less", "lessequal", "greater", "greaterequal"]).has(parent("if"), l, t.has(e0.first(), e1.has(e2.first())).no(field("elts", not_("constant")))).count(field("comparators"), 1).has(l.qualified_name.is_("sys.version_info"), e0.field_index.is_(0), e0.numeric_value.is_(3), e1.field_index.is_(1), e1.numeric_value.is_(ge(0)), e1.numeric_value.is_(le(255)), e2.field_index.is_(2), e2.numeric_value.is_(ge(256))).emit(t)

def arm14():
    l = field("left", ["attribute", "name"])
    r = field("comparators", "constant")
    return select.ast("compare").has(parent("if"), l, r).count(field("comparators"), 1).has(l.qualified_name.is_(["sys.version_info", "sys.version_info.major"]), r.numeric_value.is_(ge(256))).emit(r)

QUERY = query(
    [arm0(), arm1(), arm2()] + [arm3(branch) for branch in range(3)] + [arm4(branch) for branch in range(3)] + [arm5(branch) for branch in range(3)] + [arm6(branch) for branch in range(3)] + [arm7(branch) for branch in range(3)] + [arm8(branch) for branch in range(2)] + [arm9(branch) for branch in range(2)] + [arm10(branch) for branch in range(2)] + [arm11(), arm12(), arm13(), arm14()],
    suppress = suppress(["UP036"]),
)
