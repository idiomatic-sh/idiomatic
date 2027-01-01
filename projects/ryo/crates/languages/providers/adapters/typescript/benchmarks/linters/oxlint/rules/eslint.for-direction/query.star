load("typescript/oxlint/eslint-directives.star", "suppress")

def arm0():
    n = field("test", "binary-expression")
    i = field("left", "identifier")
    j = field("argument", "identifier")
    return select.ast("for-statement").has(n.has(i, field("operator", "punctuator", matches = r"^<=?$")), field("update", "update-expression").has(j, field("operator", "punctuator", text = "--"))).has(i.text.is_(j.text)).emit(n)

def arm1():
    n = field("test", "binary-expression")
    i = field("left", "identifier")
    j = field("left", "identifier")
    val = field("right", "literal")
    return select.ast("for-statement").has(n.has(i, field("operator", "punctuator", matches = r"^<=?$")), field("update", "assignment-expression").has(j, field("operator", "punctuator", text = "-="), val)).has(i.text.is_(j.text), val.numeric_value.is_(gt(0))).emit(n)

def arm2():
    n = field("test", "binary-expression")
    i = field("left", "identifier")
    j = field("left", "identifier")
    val = field("argument", "literal")
    return select.ast("for-statement").has(n.has(i, field("operator", "punctuator", matches = r"^<=?$")), field("update", "assignment-expression").has(j, field("operator", "punctuator", text = "+="), field("right", "unary-expression").has(field("operator", "punctuator", text = "-"), val))).has(i.text.is_(j.text), val.numeric_value.is_(gt(0))).emit(n)

def arm3():
    n = field("test", "binary-expression")
    i = field("right", "identifier")
    j = field("argument", "identifier")
    return select.ast("for-statement").has(n.has(i, field("operator", "punctuator", matches = r"^>=?$")), field("update", "update-expression").has(j, field("operator", "punctuator", text = "--"))).has(i.text.is_(j.text)).emit(n)

def arm4():
    n = field("test", "binary-expression")
    i = field("right", "identifier")
    j = field("left", "identifier")
    val = field("right", "literal")
    return select.ast("for-statement").has(n.has(i, field("operator", "punctuator", matches = r"^>=?$")), field("update", "assignment-expression").has(j, field("operator", "punctuator", text = "-="), val)).has(i.text.is_(j.text), val.numeric_value.is_(gt(0))).emit(n)

def arm5():
    n = field("test", "binary-expression")
    i = field("right", "identifier")
    j = field("left", "identifier")
    val = field("argument", "literal")
    return select.ast("for-statement").has(n.has(i, field("operator", "punctuator", matches = r"^>=?$")), field("update", "assignment-expression").has(j, field("operator", "punctuator", text = "+="), field("right", "unary-expression").has(field("operator", "punctuator", text = "-"), val))).has(i.text.is_(j.text), val.numeric_value.is_(gt(0))).emit(n)

def arm6():
    n = field("test", "binary-expression")
    i = field("left", "identifier")
    j = field("argument", "identifier")
    return select.ast("for-statement").has(n.has(i, field("operator", "punctuator", matches = r"^>=?$")), field("update", "update-expression").has(j, field("operator", "punctuator", text = "++"))).has(i.text.is_(j.text)).emit(n)

def arm7():
    n = field("test", "binary-expression")
    i = field("left", "identifier")
    j = field("left", "identifier")
    val = field("right", "literal")
    return select.ast("for-statement").has(n.has(i, field("operator", "punctuator", matches = r"^>=?$")), field("update", "assignment-expression").has(j, field("operator", "punctuator", text = "+="), val)).has(i.text.is_(j.text), val.numeric_value.is_(gt(0))).emit(n)

def arm8():
    n = field("test", "binary-expression")
    i = field("left", "identifier")
    j = field("left", "identifier")
    val = field("argument", "literal")
    return select.ast("for-statement").has(n.has(i, field("operator", "punctuator", matches = r"^>=?$")), field("update", "assignment-expression").has(j, field("operator", "punctuator", text = "-="), field("right", "unary-expression").has(field("operator", "punctuator", text = "-"), val))).has(i.text.is_(j.text), val.numeric_value.is_(gt(0))).emit(n)

def arm9():
    n = field("test", "binary-expression")
    i = field("right", "identifier")
    j = field("argument", "identifier")
    return select.ast("for-statement").has(n.has(i, field("operator", "punctuator", matches = r"^<=?$")), field("update", "update-expression").has(j, field("operator", "punctuator", text = "++"))).has(i.text.is_(j.text)).emit(n)

def arm10():
    n = field("test", "binary-expression")
    i = field("right", "identifier")
    j = field("left", "identifier")
    val = field("right", "literal")
    return select.ast("for-statement").has(n.has(i, field("operator", "punctuator", matches = r"^<=?$")), field("update", "assignment-expression").has(j, field("operator", "punctuator", text = "+="), val)).has(i.text.is_(j.text), val.numeric_value.is_(gt(0))).emit(n)

def arm11():
    n = field("test", "binary-expression")
    i = field("right", "identifier")
    j = field("left", "identifier")
    val = field("argument", "literal")
    return select.ast("for-statement").has(n.has(i, field("operator", "punctuator", matches = r"^<=?$")), field("update", "assignment-expression").has(j, field("operator", "punctuator", text = "-="), field("right", "unary-expression").has(field("operator", "punctuator", text = "-"), val))).has(i.text.is_(j.text), val.numeric_value.is_(gt(0))).emit(n)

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
    ],
    suppress = suppress(["for-direction"]),
)
