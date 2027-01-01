load("python/ruff/noqa-directives.star", "suppress")

SCOPE_OUT = ["function-def", "async-function-def", "class-def", "lambda"]

def arm0():
    lp = select.ast(["for", "async-for"])
    idx = field("elts", "name")
    val = field("elts", "name")
    ef = field("func", ["name", "attribute"])
    seq = child("name")
    sub = contains("subscript", outside = "constant")
    rs = field("value", "name")
    ri = field("slice", "name")
    return lp.has(field("target", "tuple").has(idx.first(), val.last()).count(field("elts"), 2), field("iter", "call").has(ef, child("call-arguments").has(seq.first()).first()), field("body").has(sub.has(rs.first(), ri))).has(idx.field_index.is_(0), val.field_index.is_(1), idx.static_name.is_(not_("_")), val.static_name.is_(not_("_")), ef.qualified_name.is_("builtins.enumerate"), seq.field_index.is_(0), rs.static_name.is_(seq.static_name), ri.static_name.is_(idx.static_name)).emit(sub).keyed(lp)

def arm1():
    lp = select.ast(["for", "async-for"])
    idx = field("elts", "name")
    val = field("elts", "name")
    ef = field("func", ["name", "attribute"])
    seq = child("name")
    sub = contains("subscript")
    rs = field("value", "name")
    ri = field("slice", "name")
    return lp.has(field("target", "tuple").has(idx.first(), val.last()).count(field("elts"), 2), field("iter", "call").has(ef, child("call-arguments").has(seq.first()).first()), field("orelse").has(sub.has(rs.first(), ri))).has(idx.field_index.is_(0), val.field_index.is_(1), idx.static_name.is_(not_("_")), val.static_name.is_(not_("_")), ef.qualified_name.is_("builtins.enumerate"), seq.field_index.is_(0), rs.static_name.is_(seq.static_name), ri.static_name.is_(idx.static_name)).emit(sub).keyed(lp)

def arm2():
    lp = select.ast(["for", "async-for"])
    a0 = child(not_("keyword"))
    sv = child(not_(["constant", "keyword", "starred"]), start = gt(a0.start))
    sub = contains("subscript", outside = SCOPE_OUT)
    return lp.has(field("iter", "call").has(child("call-arguments").has(a0.first(), sv.first()).no(child("keyword").has(field("arg", "identifier", text = "start"))).first()), sub).has(sv.field_index.is_(1)).emit(sub).keyed(lp)

def arm3(branch):
    lp = select.ast(["for", "async-for"])
    a0 = child(not_("keyword"))
    sv = child("constant", start = gt(a0.start))
    sub = contains("subscript", outside = SCOPE_OUT)
    base = lp.has(field("iter", "call").has(child("call-arguments").has(a0.first(), sv.first()).no(child("keyword").has(field("arg", "identifier", text = "start"))).first()), sub).has(sv.field_index.is_(1))
    if branch == 0:
        return base.has(sv.numeric_value.is_(not_(0))).emit(sub).keyed(lp)
    else:
        return base.has(sv.text.is_(["True", "False"])).emit(sub).keyed(lp)

def arm4():
    lp = select.ast(["for", "async-for"])
    sub = contains("subscript")
    return lp.has(field("iter", "call").has(child("call-arguments").has(child("keyword").has(field("arg", "identifier", text = "start"), field("value", not_("constant")).first())).first()), field("body").has(sub)).emit(sub).keyed(lp)

def arm5():
    lp = select.ast(["for", "async-for"])
    sub = contains("subscript")
    return lp.has(field("iter", "call").has(child("call-arguments").has(child("keyword").has(field("arg", "identifier", text = "start"), field("value", "constant", numeric_value = not_(0)).first())).first()), field("body").has(sub)).emit(sub).keyed(lp)

def arm6():
    lp = select.ast(["for", "async-for"])
    sub = field("targets", "subscript")
    return lp.has(contains("assign").has(sub)).emit(sub).keyed(lp)

def arm7():
    lp = select.ast(["for", "async-for"])
    sub = contains("subscript")
    t = field("targets", ["tuple", "list"])
    return lp.has(
        sub.has(ancestor("assign", outside = ["for", "async-for"]).has(t.first())),
    ).has(sub.start.is_(ge(t.start)), sub.end.is_(le(t.end))).emit(sub).keyed(lp)

def arm8():
    lp = select.ast(["for", "async-for"])
    sub = field("target", "subscript")
    return lp.has(contains(["aug-assign", "ann-assign"]).has(sub)).emit(sub).keyed(lp)

def arm9():
    lp = select.ast(["for", "async-for"])
    sub = field("targets", "subscript")
    return lp.has(contains("delete").has(sub)).emit(sub).keyed(lp)

def arm10():
    lp = select.ast(["for", "async-for"])
    sub = field("slice", "subscript")
    return lp.has(contains("delete").has(field("targets", "subscript").has(sub))).emit(sub).keyed(lp)

def arm11():
    lp = select.ast(["for", "async-for"])
    sub = field("annotation", "subscript")
    return lp.has(contains("ann-assign", outside = SCOPE_OUT).has(sub)).emit(sub).keyed(lp)

def arm12():
    lp = select.ast(["for", "async-for"])
    sub = contains("subscript", outside = SCOPE_OUT)
    ann = field("annotation")
    return lp.has(
        sub.has(ancestor("ann-assign", outside = SCOPE_OUT).has(ann)),
    ).has(sub.start.is_(ge(ann.start)), sub.end.is_(le(ann.end))).emit(sub).keyed(lp)

def arm_mut_name(mut_kinds, branch, require_value = False):
    lp = select.ast(["for", "async-for"])
    idx = field("elts", "name")
    val = field("elts", "name")
    sub = contains("subscript", outside = SCOPE_OUT)
    rs = field("value", "name")
    target_var = idx if branch == 0 else (val if branch == 1 else rs)
    m = contains("name", outside = SCOPE_OUT, static_name = target_var.static_name, start = lt(sub.start))
    if mut_kinds == ["assign", "delete"]:
        p = parent(mut_kinds).no(field("value", start = m.start))
    elif require_value:
        p = parent(mut_kinds).has(field("value"), field("target", start = m.start))
    else:
        p = parent(mut_kinds).has(field("target", start = m.start))
    return lp.has(
        field("target", "tuple").has(idx.first(), val.last()).count(field("elts"), 2),
        sub.has(rs.first(), field("slice", "name")),
        m.has(p).first(),
    ).has(idx.field_index.is_(0), val.field_index.is_(1)).emit(sub).keyed(lp)

def arm_mut_sub(mut_kinds, require_value = False):
    lp = select.ast(["for", "async-for"])
    sub = contains("subscript", outside = SCOPE_OUT)
    m = contains("subscript", outside = SCOPE_OUT, expression_key = sub.expression_key, start = lt(sub.start))
    if mut_kinds == ["assign", "delete"]:
        p = parent(mut_kinds).no(field("value", start = m.start))
    elif require_value:
        p = parent(mut_kinds).has(field("value"), field("target", start = m.start))
    else:
        p = parent(mut_kinds).has(field("target", start = m.start))
    return lp.has(
        sub,
        m.has(p).first(),
    ).emit(sub).keyed(lp)

def arm16(branch):
    lp = select.ast(["for", "async-for"])
    idx = field("elts", "name")
    val = field("elts", "name")
    sub = contains("subscript", outside = "constant")
    rs = field("value", "name")
    target_var = idx if branch == 0 else (val if branch == 1 else rs)
    mut = ancestor(["function-def", "async-function-def", "class-def"])
    return lp.has(
        field("target", "tuple").has(idx.first(), val.last()).count(field("elts"), 2),
        sub.has(rs.first(), field("slice", "name")),
        contains("name", static_name = target_var.static_name).has(parent("assign").has(mut.has(mut.start.is_(lt(sub.start))))).first(),
    ).has(idx.field_index.is_(0), val.field_index.is_(1)).emit(sub).keyed(lp)

def arm19():
    lp = select.ast(["for", "async-for"])
    sub = field("target", "subscript")
    return lp.has(contains("aug-assign", outside = SCOPE_OUT).has(sub)).emit(sub).keyed(lp)

def arm20():
    lp = select.ast(["for", "async-for"])
    t = field("target", "subscript")
    sub = field("value", "subscript")
    return lp.has(contains("aug-assign", outside = SCOPE_OUT).has(t, sub.first())).has(t.expression_key.is_(sub.expression_key)).emit(sub).keyed(lp)

def arm21():
    gen = field("generators", "comprehension")
    idx = field("elts", "name")
    val = field("elts", "name")
    ef = field("func", ["name", "attribute"])
    seq = child("name")
    sub = field("elt", "subscript")
    rs = field("value", "name")
    ri = field("slice", "name")
    return select.ast(["list-comp", "set-comp", "generator-exp"]).has(gen.has(field("target", "tuple").has(idx.first(), val.last()).count(field("elts"), 2), field("iter", "call").has(ef, child("call-arguments").has(seq.first()).first())).first(), sub.has(rs.first(), ri)).has(gen.field_index.is_(0), idx.field_index.is_(0), val.field_index.is_(1), idx.static_name.is_(not_("_")), val.static_name.is_(not_("_")), ef.qualified_name.is_("builtins.enumerate"), seq.field_index.is_(0), rs.static_name.is_(seq.static_name), ri.static_name.is_(idx.static_name)).emit(sub).keyed(gen)

def arm22():
    gen = field("generators", "comprehension")
    idx = field("elts", "name")
    val = field("elts", "name")
    ef = field("func", ["name", "attribute"])
    seq = child("name")
    sub = field("value", "subscript")
    rs = field("value", "name")
    ri = field("slice", "name")
    return select.ast("dict-comp").has(gen.has(field("target", "tuple").has(idx.first(), val.last()).count(field("elts"), 2), field("iter", "call").has(ef, child("call-arguments").has(seq.first()).first())).first(), sub.has(rs.first(), ri).first()).has(gen.field_index.is_(0), idx.field_index.is_(0), val.field_index.is_(1), idx.static_name.is_(not_("_")), val.static_name.is_(not_("_")), ef.qualified_name.is_("builtins.enumerate"), seq.field_index.is_(0), rs.static_name.is_(seq.static_name), ri.static_name.is_(idx.static_name)).emit(sub).keyed(gen)

def arm23():
    gen = field("generators", "comprehension")
    idx = field("elts", "name")
    val = field("elts", "name")
    ef = field("func", ["name", "attribute"])
    seq = child("name")
    sub = contains("subscript")
    rs = field("value", "name")
    ri = field("slice", "name")
    return select.ast(["list-comp", "set-comp", "generator-exp"]).has(gen.has(field("target", "tuple").has(idx.first(), val.last()).count(field("elts"), 2), field("iter", "call").has(ef, child("call-arguments").has(seq.first()).first())).first(), field("elt").has(sub.has(rs.first(), ri))).has(gen.field_index.is_(0), idx.field_index.is_(0), val.field_index.is_(1), idx.static_name.is_(not_("_")), val.static_name.is_(not_("_")), ef.qualified_name.is_("builtins.enumerate"), seq.field_index.is_(0), rs.static_name.is_(seq.static_name), ri.static_name.is_(idx.static_name)).emit(sub).keyed(gen)

QUERY = query(
    [arm0(), arm1(), arm21(), arm22(), arm23()],
    unless = [arm2()]
    + [arm3(branch) for branch in range(2)]
    + [arm4(), arm5(), arm6(), arm7(), arm8(), arm9(), arm10(), arm11(), arm12()]
    + [arm_mut_name(["assign", "delete"], b) for b in range(3)]
    + [arm_mut_sub(["assign", "delete"]), arm_mut_sub("ann-assign", require_value = True)]
    + [arm16(b) for b in range(3)]
    + [arm_mut_name("aug-assign", b) for b in range(3)]
    + [arm_mut_sub("aug-assign")]
    + [arm_mut_name("ann-assign", b, require_value = True) for b in range(3)]
    + [arm19(), arm20()],
    suppress = suppress(["PLR1736"]),
)
