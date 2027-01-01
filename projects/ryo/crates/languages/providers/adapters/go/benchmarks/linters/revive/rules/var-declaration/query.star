load("go/revive/revive-directives.star", "suppress")

def arm0():
    z = child(["int-literal", "float-literal", "false", "nil"])
    return select.ast("var-spec").has(field("type"), field("value", "expression-list").has(z).count(child(), 1)).has(z.text.is_(["0", "0.0", "false", "nil"])).emit(z)

def arm1():
    z = child(["interpreted-string-literal", "raw-string-literal"])
    return select.ast("var-spec").has(field("type"), field("value", "expression-list").has(z).count(child(), 1)).has(z.string_decoded.is_("")).emit(z)

def arm2(branch):
    t = field("type", "type-identifier")
    v = child(["int-literal", "float-literal", "rune-literal", "true"])
    base = select.ast("var-spec").has(t.first(), field("value", "expression-list").has(v.first()).count(child(), 1))
    if branch == 0:
        return base.has(t.static_name.is_("int"), v.numeric_float.is_(0), v.text.is_(not_("0"))).emit(t)
    elif branch == 1:
        return base.has(t.static_name.is_("float64"), v.numeric_float.is_(1), v.text.is_(not_("0.0"))).emit(t)
    elif branch == 2:
        return base.has(t.static_name.is_("rune"), v.text.starts_with("'")).emit(t)
    else:
        return base.has(t.static_name.is_("bool"), v.text.is_("true")).emit(t)

def arm3():
    t = field("type", "type-identifier")
    v = child(["interpreted-string-literal", "raw-string-literal"])
    return select.ast("var-spec").has(t.first(), field("value", "expression-list").has(v.first()).count(child(), 1)).has(t.static_name.is_("string"), v.string_decoded.is_(not_(""))).emit(t)

def arm4():
    t = field("type", "type-identifier")
    r = field("result", "type-identifier")
    return select.ast("var-spec").has(t.first(), field("value", "expression-list").has(child("call-expression").has(field("function", "identifier").has(declaration("function-declaration").has(r))).first()).count(child(), 1)).has(t.static_name.is_(r.static_name)).emit(t)

def arm5():
    t = field("type", "type-identifier")
    ct = field("type", "type-identifier")
    return select.ast("var-spec").has(t.first(), field("value", "expression-list").has(child("composite-literal").has(ct.first()).first()).count(child(), 1)).has(t.static_name.is_(ct.static_name)).emit(t)

QUERY = query(
    [arm0(), arm1()] + [arm2(branch) for branch in range(4)] + [arm3(), arm4(), arm5()],
    suppress = suppress(["var-declaration"]),
)
