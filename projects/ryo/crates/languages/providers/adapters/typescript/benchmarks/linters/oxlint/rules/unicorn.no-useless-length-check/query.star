load("typescript/oxlint/eslint-directives.star", "suppress")

def arm0():
    owner = select.ast("logical-expression", op = "||")
    n = child("binary-expression", op = "===")
    a = field("object", "identifier")
    l = field("property", ["identifier", "literal", "template-literal"])
    b = field("object", "identifier")
    return owner.has(n.has(field("left", "member-expression").has(a, l), field("right", "literal", text = "0")), child("call-expression").has(field("callee", "member-expression").has(b, field("property", "identifier", text = "every")))).has(a.text.is_(b.text), l.static_name.is_("length")).emit(n).keyed(owner)

def arm1():
    owner = select.ast("logical-expression", op = "||")
    n = field("right", "binary-expression", op = "===")
    a = field("object", "identifier")
    l = field("property", ["identifier", "literal", "template-literal"])
    b = field("object", "identifier")
    return owner.has(field("left", "logical-expression", op = "||").has(n.has(field("left", "member-expression").has(a, l), field("right", "literal", text = "0"))), field("right", "call-expression").has(field("callee", "member-expression").has(b, field("property", "identifier", text = "every")))).has(a.text.is_(b.text), l.static_name.is_("length")).emit(n).keyed(owner)

def arm2():
    owner = select.ast("logical-expression", op = "||")
    n = field("left", "binary-expression", op = "===")
    a = field("object", "identifier")
    l = field("property", ["identifier", "literal", "template-literal"])
    b = field("object", "identifier")
    return owner.has(n.has(field("left", "member-expression").has(a, l), field("right", "literal", text = "0")), field("right", "logical-expression", op = "||").has(field("left", "call-expression").has(field("callee", "member-expression").has(b, field("property", "identifier", text = "every"))))).has(a.text.is_(b.text), l.static_name.is_("length")).emit(n).keyed(owner)

def arm3():
    owner = select.ast("logical-expression", op = "||")
    n = field("left", "binary-expression", op = "===")
    a = field("object", "identifier")
    l = field("property", ["identifier", "literal", "template-literal"])
    b = field("object", "identifier")
    return owner.has(field("left", "logical-expression", op = "||").has(n.has(field("left", "member-expression").has(a, l), field("right", "literal", text = "0")), field("right", "call-expression").has(field("callee", "member-expression").has(b, field("property", "identifier", text = "every"))))).has(a.text.is_(b.text), l.static_name.is_("length")).emit(n).keyed(owner)

def arm4():
    owner = select.ast("logical-expression", op = "&&")
    n = child("binary-expression", op = ["!==", ">"])
    a = field("object", "identifier")
    l = field("property", ["identifier", "literal", "template-literal"])
    b = field("object", "identifier")
    return owner.has(n.has(field("left", "member-expression").has(a, l), field("right", "literal", text = "0")), child("call-expression").has(field("callee", "member-expression").has(b, field("property", "identifier", text = "some")))).has(a.text.is_(b.text), l.static_name.is_("length")).emit(n).keyed(owner)

def arm5():
    owner = select.ast("logical-expression", op = "&&")
    n = field("right", "binary-expression", op = ["!==", ">"])
    a = field("object", "identifier")
    l = field("property", ["identifier", "literal", "template-literal"])
    b = field("object", "identifier")
    return owner.has(field("left", "logical-expression", op = "&&").has(n.has(field("left", "member-expression").has(a, l), field("right", "literal", text = "0"))), field("right", "call-expression").has(field("callee", "member-expression").has(b, field("property", "identifier", text = "some")))).has(a.text.is_(b.text), l.static_name.is_("length")).emit(n).keyed(owner)

def arm6():
    owner = select.ast("logical-expression", op = "&&")
    n = field("left", "binary-expression", op = ["!==", ">"])
    a = field("object", "identifier")
    l = field("property", ["identifier", "literal", "template-literal"])
    b = field("object", "identifier")
    return owner.has(n.has(field("left", "member-expression").has(a, l), field("right", "literal", text = "0")), field("right", "logical-expression", op = "&&").has(field("left", "call-expression").has(field("callee", "member-expression").has(b, field("property", "identifier", text = "some"))))).has(a.text.is_(b.text), l.static_name.is_("length")).emit(n).keyed(owner)

def arm7():
    owner = select.ast("logical-expression", op = "&&")
    n = field("left", "binary-expression", op = ["!==", ">"])
    a = field("object", "identifier")
    l = field("property", ["identifier", "literal", "template-literal"])
    b = field("object", "identifier")
    return owner.has(field("left", "logical-expression", op = "&&").has(n.has(field("left", "member-expression").has(a, l), field("right", "literal", text = "0")), field("right", "call-expression").has(field("callee", "member-expression").has(b, field("property", "identifier", text = "some"))))).has(a.text.is_(b.text), l.static_name.is_("length")).emit(n).keyed(owner)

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
    suppress = suppress(["no-useless-length-check"]),
)
