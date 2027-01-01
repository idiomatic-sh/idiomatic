load("typescript/oxlint/eslint-directives.star", "suppress")

CONST_VALS = ["literal", "object-expression", "array-expression", "function-expression", "arrow-function-expression", "class-expression"]
TEST_OWNERS = ["if-statement", "while-statement", "do-while-statement", "for-statement", "conditional-expression"]

def arm0():
    a = child("punctuator", text = "(")
    b = child("punctuator", text = ")")
    return select.ast(["if-statement", "while-statement", "do-while-statement", "for-statement"]).count(child("punctuator", text = "("), gt(1)).has(
        field("test", CONST_VALS),
        a.last(),
        b.first(),
    ).emit(a).span(a, b)

def arm1():
    n = field("test", CONST_VALS)
    return select.ast(["if-statement", "conditional-expression", "do-while-statement", "for-statement"]).has(n).no(contains("yield-expression")).emit(n)

def unless_arm1_double_paren():
    n = field("test", CONST_VALS)
    return select.ast(["if-statement", "conditional-expression", "do-while-statement", "for-statement"]).count(child("punctuator", text = "("), gt(1)).has(n).emit(n)

def arm2():
    n = field("test", CONST_VALS)
    return select.ast("while-statement").has(n).no(contains("yield-expression")).count(child("punctuator", text = "("), 1).has(n.text.is_(not_("true"))).emit(n)

def arm3():
    n = field("test", "unary-expression")
    return select.ast(TEST_OWNERS).has(n.has(field("operator", "keyword", text = "void"))).emit(n)

def arm4():
    n = field("test", "identifier", text = "undefined")
    return select.ast(TEST_OWNERS).has(n).has(n.binding_state.is_("builtin")).emit(n)

def arm5():
    n = field("test", "unary-expression")
    return select.ast(TEST_OWNERS).has(n.has(field("argument", "literal"))).emit(n)

def arm6():
    n = field("test", "unary-expression", op = "typeof")
    return select.ast(TEST_OWNERS).has(n).emit(n)

def arm7():
    n = field("test", "unary-expression", op = "!")
    return select.ast(TEST_OWNERS).has(n.has(field("argument", CONST_VALS))).emit(n)

def arm8():
    n = field("test", "unary-expression")
    return select.ast(TEST_OWNERS).has(n.has(field("argument", "array-expression").no(field("elements", not_("literal"))))).emit(n)

def arm9():
    n = field("test", "binary-expression")
    return select.ast(TEST_OWNERS).has(n.has(field("left", "literal"), field("right", "literal"))).emit(n)

def arm10():
    n = field("test", "template-literal")
    return select.ast(TEST_OWNERS).has(n.no(field("expressions", not_("literal")))).emit(n)

def arm11():
    n = field("test", "template-literal")
    return select.ast(TEST_OWNERS).has(n.has(contains("template", matches = r"^\x60.+\$[{]"))).emit(n)

def arm12():
    n = field("test", "new-expression")
    return select.ast(TEST_OWNERS).has(n).emit(n)

def arm13():
    n = field("test", "call-expression")
    v_bool = field("callee", "identifier", text = "Boolean")
    return select.ast(TEST_OWNERS).has(n.has(v_bool).no(field("arguments", not_("literal")))).has(v_bool.binding_state.is_("builtin")).emit(n)

def arm14():
    n = field("test", "assignment-expression", op = "=")
    return select.ast(TEST_OWNERS).has(n.has(field("right", CONST_VALS))).emit(n)

def arm15():
    n = field("test", "assignment-expression", op = "||=")
    return select.ast(TEST_OWNERS).has(n.has(field("right", "literal", text = "true"))).emit(n)

def arm16():
    n = field("test", "logical-expression", op = "||")
    return select.ast(TEST_OWNERS).has(n.has(child("literal").has(child(["boolean", "numeric"], matches = r"^(true|[1-9]|0[.][0-9]*[1-9])")))).emit(n)

def arm17():
    n = field("test", "logical-expression", op = "&&")
    return select.ast(TEST_OWNERS).has(n.has(child("literal").has(child(["boolean", "numeric", "null", "string"], matches = r"^(false|null|0[xXoObB]?0*n?|''|\x22\x22)$")))).emit(n)

def arm18():
    n = field("test", "logical-expression")
    return select.ast(TEST_OWNERS).has(n.has(field("left", CONST_VALS), field("right", CONST_VALS))).emit(n)

def arm19():
    a = child("punctuator", text = "(")
    b = child("punctuator", text = ")")
    return select.ast("if-statement").count(child("punctuator", text = "("), gt(1)).has(
        field("test", "sequence-expression").has(field("expressions", CONST_VALS).no(before())),
        a.last(),
        b.first(),
    ).emit(a).span(a, b)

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
        arm13(),
        arm14(),
        arm15(),
        arm16(),
        arm17(),
        arm18(),
        arm19(),
    ],
    unless = unless_arm1_double_paren(),
    suppress = suppress(["no-constant-condition"]),
)
