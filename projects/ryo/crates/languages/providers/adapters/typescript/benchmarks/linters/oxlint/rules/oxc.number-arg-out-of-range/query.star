load("typescript/oxlint/eslint-directives.star", "suppress")

def arm0(branch):
    method = field("property", "identifier", text = ["toString", "toFixed", "toExponential", "toPrecision"])
    firstArg = field("arguments")
    x = field("arguments", "literal")
    base = select.ast("call-expression").has(field("callee", "member-expression").has(method), firstArg.first(), x.has(child("numeric", matches = not_(r"n$")))).count(child("punctuator", text = "("), 1).has(firstArg.start.is_(x.start))
    if branch == 0:
        return base.has(method.text.is_("toString"), x.numeric_value.is_(gt(36)))
    elif branch == 1:
        return base.has(method.text.is_("toString"), x.numeric_value.is_(lt(2)))
    elif branch == 2:
        return base.has(method.text.is_("toFixed"), x.numeric_value.is_(gt(20)))
    elif branch == 3:
        return base.has(method.text.is_("toExponential"), x.numeric_value.is_(gt(20)))
    elif branch == 4:
        return base.has(method.text.is_("toPrecision"), x.numeric_value.is_(gt(21)))
    else:
        return base.has(method.text.is_("toPrecision"), x.numeric_value.is_(lt(1)))

def arm1(branch):
    method = field("property", ["literal", "template-literal"])
    firstArg = field("arguments")
    x = field("arguments", "literal")
    base = select.ast("call-expression").has(field("callee", "member-expression").has(method), firstArg.first(), x.has(child("numeric", matches = not_(r"n$")))).count(child("punctuator", text = "("), 1).has(firstArg.start.is_(x.start))
    if branch == 0:
        return base.has(method.string_decoded.is_("toString"), x.numeric_value.is_(gt(36)))
    elif branch == 1:
        return base.has(method.string_decoded.is_("toString"), x.numeric_value.is_(lt(2)))
    elif branch == 2:
        return base.has(method.string_decoded.is_("toFixed"), x.numeric_value.is_(gt(20)))
    elif branch == 3:
        return base.has(method.string_decoded.is_("toExponential"), x.numeric_value.is_(gt(20)))
    elif branch == 4:
        return base.has(method.string_decoded.is_("toPrecision"), x.numeric_value.is_(gt(21)))
    else:
        return base.has(method.string_decoded.is_("toPrecision"), x.numeric_value.is_(lt(1)))

def arm2():
    firstArg = field("arguments")
    x = field("arguments", "literal")
    return select.ast("call-expression").has(field("callee", "member-expression").has(field("property", "identifier", text = "toString")), firstArg.first(), x.has(child("numeric", matches = r"^(?:[01]|36)[.][0-9]*[1-9]"))).has(firstArg.start.is_(x.start))

def arm3():
    firstArg = field("arguments")
    x = field("arguments", "literal")
    return select.ast("call-expression").has(field("callee", "member-expression").has(field("property", "identifier", text = "toPrecision")), firstArg.first(), x.has(child("numeric", matches = r"^0[.]"))).has(firstArg.start.is_(x.start))

QUERY = query(
    [arm0(branch) for branch in range(6)] + [arm1(branch) for branch in range(6)] + [arm2(), arm3()],
    suppress = suppress(["number-arg-out-of-range"]),
)
