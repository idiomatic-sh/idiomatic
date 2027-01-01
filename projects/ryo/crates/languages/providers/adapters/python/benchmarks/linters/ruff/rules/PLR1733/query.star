load("python/ruff/noqa-directives.star", "suppress")

OUTSIDE_FN = ["function-def", "async-function-def", "class-def", "lambda"]

def items_iter(d):
    return field("iter", "call").has(
        field("func", "attribute").has(d.first(), field("attr", "identifier", text = "items")),
    ).no(child("call-arguments").has(child()))

def arm0():
    lp = select.ast(["for", "async-for"])
    k = field("elts", "name")
    v = field("elts", "name")
    d = field("value", "name")
    sub = contains("subscript", outside = "constant")
    rd = field("value", "name")
    rk = field("slice", "name")
    return lp.has(
        field("target", "tuple").has(k.first(), v.last()).count(field("elts"), 2),
        items_iter(d),
        field("body").has(sub.has(rd.first(), rk)),
    ).has(
        k.field_index.is_(0), v.field_index.is_(1),
        k.static_name.is_(not_("_")), v.static_name.is_(not_("_")),
        rd.static_name.is_(d.static_name), rk.static_name.is_(k.static_name),
    ).emit(sub).keyed(lp)

def arm1():
    lp = select.ast(["for", "async-for"])
    k = field("elts", "name")
    v = field("elts", "name")
    sub = field("targets", "subscript")
    return lp.has(
        field("target", "tuple").has(k.first(), v.last()).count(field("elts"), 2),
        items_iter(field("value", "name")),
        field("body", "assign").has(sub),
    ).has(k.field_index.is_(0), v.field_index.is_(1)).emit(sub).keyed(lp)

def arm2():
    lp = select.ast(["for", "async-for"])
    sub = field("targets", "subscript")
    return lp.has(contains("assign").has(sub)).emit(sub).keyed(lp)

def arm3():
    lp = select.ast(["for", "async-for"])
    sub = contains("subscript")
    return lp.has(sub.has(ancestor(["tuple", "list"]).has(parent("assign")))).emit(sub).keyed(lp)

def arm4():
    lp = select.ast(["for", "async-for"])
    sub = field("target", "subscript")
    return lp.has(contains(["aug-assign", "ann-assign"]).has(sub)).emit(sub).keyed(lp)

def arm5():
    lp = select.ast(["for", "async-for"])
    sub = field("targets", "subscript")
    return lp.has(contains("delete").has(sub)).emit(sub).keyed(lp)

def arm6():
    lp = select.ast(["for", "async-for"])
    sub = field("slice", "subscript")
    return lp.has(contains("delete").has(field("targets", "subscript").has(sub))).emit(sub).keyed(lp)

def arm7():
    lp = select.ast(["for", "async-for"])
    sub = field("annotation", "subscript")
    return lp.has(contains("ann-assign", outside = OUTSIDE_FN).has(sub)).emit(sub).keyed(lp)

def arm8():
    lp = select.ast(["for", "async-for"])
    sub = contains("subscript", outside = OUTSIDE_FN)
    ann = field("annotation")
    return lp.has(sub.has(ancestor("ann-assign", outside = OUTSIDE_FN).has(ann))).has(
        sub.start.is_(ge(ann.start)), sub.end.is_(le(ann.end)),
    ).emit(sub).keyed(lp)

def unless_mut_name(mut_kinds, target_field, need_value, branch):
    lp = select.ast(["for", "async-for"])
    k = field("elts", "name")
    v = field("elts", "name")
    sub = contains("subscript", outside = "constant")
    rd = field("value", "name")
    key_var = k if branch == 0 else (v if branch == 1 else rd)
    t = field(target_field, "name", static_name = key_var.static_name)
    mut = contains(mut_kinds, outside = OUTSIDE_FN, start = lt(sub.start)).has(t, field("value")).first() if need_value else contains(mut_kinds, outside = OUTSIDE_FN, start = lt(sub.start)).has(t).first()
    return lp.has(
        field("target", "tuple").has(k.first(), v.last()).count(field("elts"), 2),
        sub.has(rd.first(), field("slice", "name")),
        mut,
    ).has(k.field_index.is_(0), v.field_index.is_(1)).emit(sub).keyed(lp)

def unless_mut_sub(mut_kinds, target_field, need_value):
    lp = select.ast(["for", "async-for"])
    sub = contains("subscript", outside = "constant")
    t = field(target_field, "subscript", expression_key = sub.expression_key)
    mut = contains(mut_kinds, outside = OUTSIDE_FN, start = lt(sub.start)).has(t, field("value")).first() if need_value else contains(mut_kinds, outside = OUTSIDE_FN, start = lt(sub.start)).has(t).first()
    return lp.has(sub, mut).emit(sub).keyed(lp)

def arm12(branch):
    lp = select.ast(["for", "async-for"])
    k = field("elts", "name")
    v = field("elts", "name")
    sub = contains("subscript", outside = "constant")
    rd = field("value", "name")
    key_var = k if branch == 0 else (v if branch == 1 else rd)
    mut = nearest(["function-def", "async-function-def", "class-def"])
    t = contains("name", static_name = key_var.static_name, start = lt(sub.start))
    return lp.has(
        field("target", "tuple").has(k.first(), v.last()).count(field("elts"), 2),
        sub.has(rd.first(), field("slice", "name")),
        t.has(parent("assign").has(mut)).first(),
    ).has(k.field_index.is_(0), v.field_index.is_(1), mut.start.is_(gt(lp.start))).emit(sub).keyed(lp)

def arm15():
    lp = select.ast(["for", "async-for"])
    sub = field("target", "subscript")
    return lp.has(contains("aug-assign", outside = OUTSIDE_FN).has(sub)).emit(sub).keyed(lp)

def arm16():
    lp = select.ast(["for", "async-for"])
    t = field("target", "subscript")
    sub = field("value", "subscript")
    return lp.has(contains("aug-assign", outside = OUTSIDE_FN).has(t, sub.first())).has(t.expression_key.is_(sub.expression_key)).emit(sub).keyed(lp)

def comp_arm(owners, sub_attach):
    gen = field("generators", "comprehension")
    k = field("elts", "name")
    v = field("elts", "name")
    d = field("value", "name")
    rd = field("value", "name")
    rk = field("slice", "name")
    gen_branch = gen.has(field("target", "tuple").has(k.first(), v.last()).count(field("elts"), 2), items_iter(d))
    root, sub = sub_attach(select.ast(owners), gen_branch, rd, rk)
    return root.has(
        k.field_index.is_(0), v.field_index.is_(1),
        k.static_name.is_(not_("_")), v.static_name.is_(not_("_")),
        rd.static_name.is_(d.static_name), rk.static_name.is_(k.static_name),
    ).emit(sub).keyed(gen)

def arm17():
    def att(root, gen_b, rd, rk):
        sub = field("elt", "subscript")
        return root.has(gen_b, sub.has(rd.first(), rk)), sub
    return comp_arm(["list-comp", "set-comp", "generator-exp"], att)

def arm18():
    def att(root, gen_b, rd, rk):
        sub = field("value", "subscript")
        return root.has(gen_b, sub.has(rd.first(), rk).first()), sub
    return comp_arm("dict-comp", att)

def arm19():
    def att(root, gen_b, rd, rk):
        sub = field("ifs", "subscript")
        return root.has(gen_b.has(sub.has(rd.first(), rk))), sub
    return comp_arm(["list-comp", "set-comp", "dict-comp", "generator-exp"], att)

def arm20():
    def att(root, gen_b, rd, rk):
        sub = contains("subscript")
        return root.has(gen_b.has(field("ifs").has(sub.has(rd.first(), rk)))), sub
    return comp_arm(["list-comp", "set-comp", "dict-comp", "generator-exp"], att)

def arm21():
    sub = contains("subscript")
    rd = field("value", "name")
    rk = field("slice", "name")
    k = field("elts", "name", static_name = rk.static_name)
    v = field("elts", "name")
    d = field("value", "name", static_name = rd.static_name)
    gen = field("generators", "comprehension").has(
        field("target", "tuple").has(k.first(), v.last()).count(field("elts"), 2),
        items_iter(d),
    ).first()
    return select.ast(["list-comp", "set-comp", "generator-exp"]).has(
        field("elt").has(sub.has(rd.first(), rk)),
        gen,
    ).has(
        k.field_index.is_(0), v.field_index.is_(1),
        k.static_name.is_(not_("_")), v.static_name.is_(not_("_")),
    ).emit(sub).keyed(gen)

QUERY = query(
    [arm0(), arm17(), arm18(), arm19(), arm20(), arm21()],
    unless = [arm1(), arm2(), arm3(), arm4(), arm5(), arm6(), arm7(), arm8()]
        + [unless_mut_name(["assign", "delete"], "targets", False, b) for b in range(3)]
        + [unless_mut_sub(["assign", "delete"], "targets", False)]
        + [unless_mut_sub("ann-assign", "target", True)]
        + [arm12(b) for b in range(3)]
        + [unless_mut_name("aug-assign", "target", False, b) for b in range(3)]
        + [unless_mut_sub("aug-assign", "target", False)]
        + [unless_mut_name("ann-assign", "target", True, b) for b in range(3)]
        + [arm15(), arm16()],
    suppress = suppress(["PLR1733"]),
)
