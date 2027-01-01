load("typescript/oxlint/eslint-directives.star", "suppress")

def arm0():
    x = field("arguments", "literal")
    y = field("arguments", "literal")
    inner = field("arguments", "call-expression").count(child("punctuator", text = "("), 1).has(
        field("callee", "member-expression").has(field("object", "identifier", text = "Math"), field("property", "identifier", text = "max")),
        y.has(child("numeric", matches = not_(r"n$")).first()).first(),
    )
    return select.ast("call-expression").count(child("punctuator", text = "("), 1).has(
        field("callee", "member-expression").has(field("object", "identifier", text = "Math"), field("property", "identifier", text = "min")),
        x.has(child("numeric", matches = not_(r"n$")).first()),
        inner.first(),
    ).has(x.numeric_value.is_(lt(y.numeric_value)))

def arm1():
    x = field("arguments", "literal")
    y = field("arguments", "literal")
    inner = field("arguments", "call-expression").count(child("punctuator", text = "("), 1).has(
        field("callee", "member-expression").has(field("object", "identifier", text = "Math"), field("property", "identifier", text = "min")),
        y.has(child("numeric", matches = not_(r"n$")).first()).first(),
    )
    return select.ast("call-expression").count(child("punctuator", text = "("), 1).has(
        field("callee", "member-expression").has(field("object", "identifier", text = "Math"), field("property", "identifier", text = "max")),
        x.has(child("numeric", matches = not_(r"n$")).first()),
        inner.first(),
    ).has(x.numeric_value.is_(gt(y.numeric_value)))

def arm2():
    p = field("property", ["literal", "template-literal"])
    x = field("arguments", "literal")
    y = field("arguments", "literal")
    inner = field("arguments", "call-expression").has(
        field("callee", "member-expression").has(field("object", "identifier", text = "Math"), field("property", "identifier", text = "max")),
        y.first(),
    )
    return select.ast("call-expression").has(
        field("callee", "member-expression").has(field("object", "identifier", text = "Math"), p),
        x,
        inner.first(),
    ).has(p.string_decoded.is_("min"), x.numeric_value.is_(lt(y.numeric_value)))

QUERY = query(
    [arm0(), arm1(), arm2()],
    suppress = suppress(["bad-min-max-func"]),
)
