load("typescript/oxlint/eslint-directives.star", "suppress")

def arm0():
    n = field("left", "identifier")
    return select.ast(["assignment-expression", "for-in-statement", "for-of-statement"]).has(n).has(n.binding_kind.is_(["import", "namespace"]), n.binding_access.is_(not_("read"))).emit(n)

def arm1():
    n = field("argument", "identifier")
    return select.ast("update-expression").has(n).has(n.binding_kind.is_(["import", "namespace"]), n.binding_access.is_(not_("read"))).emit(n)

def arm2():
    n = contains("identifier")
    return select.ast("assignment-expression").has(field("left", ["array-pattern", "object-pattern"]).has(n)).has(n.binding_kind.is_(["import", "namespace"]), n.binding_access.is_(not_("read"))).emit(n)

def arm3():
    n = field("left", "member-expression")
    obj = field("object", "identifier")
    return select.ast(["assignment-expression", "for-in-statement", "for-of-statement"]).has(n.has(obj).no(child("punctuator", text = "("))).has(obj.binding_kind.is_("namespace")).emit(n)

def arm4():
    n = field("argument", "member-expression")
    obj = field("object", "identifier")
    return select.ast("update-expression").has(n.has(obj).no(child("punctuator", text = "("))).has(obj.binding_kind.is_("namespace")).emit(n)

def arm5():
    n = contains("member-expression")
    obj = field("object", "identifier")
    return select.ast("assignment-expression").has(field("left", ["array-pattern", "object-pattern"]).has(n.has(obj).no(child("punctuator", text = "(")))).has(obj.binding_kind.is_("namespace")).emit(n)

def arm6():
    n = field("argument", "member-expression")
    obj = field("object", "identifier")
    return select.ast("unary-expression", op = "delete").has(n.has(obj).no(child("punctuator", text = "("))).no(child("punctuator", text = "(")).has(obj.binding_kind.is_("namespace")).emit(n)

def arm7():
    n = field("expression", "member-expression")
    obj = field("object", "identifier")
    return select.ast("unary-expression", op = "delete").has(field("argument", "chain-expression").has(n.has(obj).no(child("punctuator", text = "(")))).no(child("punctuator", text = "(")).has(obj.binding_kind.is_("namespace")).emit(n)

def arm8():
    n = field("arguments", "identifier")
    g = field("object", "identifier", text = ["Object", "Reflect"])
    return select.ast("call-expression").has(n.count(after(), 1), field("callee", "member-expression").has(g, field("property", "identifier", text = ["assign", "defineProperty", "defineProperties", "freeze", "setPrototypeOf", "deleteProperty", "set"])).no(child("punctuator", text = "["))).count(child("punctuator", text = "("), 1).has(g.binding_state.is_("builtin"), n.binding_kind.is_("namespace")).emit(n)

def arm9():
    n = field("arguments", "identifier")
    g = field("object", "identifier", text = ["Object", "Reflect"])
    m = field("property", ["literal", "template-literal"])
    return select.ast("call-expression").has(n.count(after(), 1), field("callee", "member-expression").has(g, m)).count(child("punctuator", text = "("), 1).has(g.binding_state.is_("builtin"), n.binding_kind.is_("namespace"), m.string_decoded.is_(["assign", "defineProperty", "defineProperties", "freeze", "setPrototypeOf", "deleteProperty", "set"])).emit(n)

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
        arm8(),
        arm9(),
    ],
    suppress = suppress(["no-import-assign"]),
)
