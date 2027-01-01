load("typescript/oxlint/eslint-directives.star", "suppress")

def arm0():
    n = field("key", "identifier", text = "then")
    return select.ast(["property", "method-definition", "property-definition"]).has(n).no(parent("object-pattern")).emit(n)

def arm1():
    n = field("key", ["literal", "template-literal"])
    return select.ast(["property", "method-definition", "property-definition"]).has(n).no(parent("object-pattern")).has(n.string_decoded.is_("then")).emit(n)

def arm2():
    n = field("left", "member-expression")
    return select.ast("assignment-expression").has(n.has(child("punctuator", text = "."), field("property", "identifier", text = "then"))).emit(n)

def arm3():
    n = field("property", ["literal", "template-literal"])
    return select.ast("assignment-expression").has(field("left", "member-expression").has(n)).has(n.string_decoded.is_("then")).emit(n)

def arm4():
    n = field("id", "identifier", text = "then")
    return select.ast("export-named-declaration").has(field("declaration", ["function-declaration", "class-declaration"]).has(n)).emit(n)

def arm5():
    n = field("id", "identifier", text = "then")
    return select.ast("export-named-declaration").has(field("declaration", "variable-declaration").has(field("declarations", "variable-declarator").has(n))).emit(n)

def arm6():
    n = field("exported", ["identifier", "literal"])
    return select.ast("export-specifier").has(n).has(n.static_name.is_("then")).emit(n)

def arm7():
    k = field("property", ["identifier", "literal", "template-literal"])
    n = field("arguments", ["literal", "template-literal"])
    return select.ast("call-expression").has(field("callee", "member-expression").has(field("object", "identifier", text = ["Object", "Reflect"]), k).no(child("punctuator", text = "?.")), n.count(after(), 2)).no(child("punctuator", text = "?.")).count(field("arguments"), 3).has(k.static_name.is_("defineProperty"), n.string_decoded.is_("then")).emit(n)

def arm8():
    k = field("property", ["identifier", "literal", "template-literal"])
    ref = field("arguments", "identifier")
    return select.ast("call-expression").has(field("callee", "member-expression").has(field("object", "identifier", text = ["Object", "Reflect"]), k).no(child("punctuator", text = "?.")), ref.count(after(), 2)).no(child("punctuator", text = "?.")).count(field("arguments"), 3).has(k.static_name.is_("defineProperty"), ref.binding_depth.is_(1), ref.binding_target.is_("string"), ref.string_decoded.is_("then")).emit(ref)

def arm9():
    n = field("elements", "literal")
    return select.ast("call-expression").has(field("callee", "member-expression").has(field("object", "identifier", text = "Object"), field("property", "identifier", text = "fromEntries")), field("arguments", "array-expression").has(field("elements", "array-expression").has(n.first()))).has(n.string_decoded.is_("then")).emit(n)

def arm10():
    ref = field("key", "identifier")
    return select.ast(["property", "method-definition", "property-definition"]).has(ref, child("punctuator", text = "[")).has(ref.binding_depth.is_(1), ref.binding_target.is_("string"), ref.string_decoded.is_("then")).emit(ref)

def arm11():
    ref = field("property", "identifier")
    return select.ast("assignment-expression").has(field("left", "member-expression").has(ref, child("punctuator", text = "["))).has(ref.binding_depth.is_(1), ref.binding_target.is_("string"), ref.string_decoded.is_("then")).emit(ref)

def arm12():
    n = field("value", "identifier", text = "then")
    return select.ast("export-named-declaration").has(field("declaration", "variable-declaration").has(field("declarations", "variable-declarator").has(field("id", "object-pattern").has(contains("property").has(n))))).emit(n)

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
        arm10(),
        arm11(),
        arm12(),
    ],
    suppress = suppress(["no-thenable"]),
)
