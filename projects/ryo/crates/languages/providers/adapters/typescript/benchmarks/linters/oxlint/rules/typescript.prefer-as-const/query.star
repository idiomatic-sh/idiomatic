load("typescript/oxlint/eslint-directives.star", "suppress")

def arm0():
    a = field("expression", "literal")
    n = field("literal", "literal")
    return select.ast("ts-as-expression").has(a, field("type-annotation", "ts-literal-type").has(n.has(child(["numeric", "string"], matches = not_(r"n$"))))).no(child("punctuator", text = "(")).has(a.expression_key.is_(n.expression_key)).emit(n)

def arm1():
    n = field("literal", "literal")
    a = field("init", "literal")
    return select.ast("variable-declarator").has(field("id", "identifier").has(field("type-annotation", "ts-type-annotation").has(field("type-annotation", "ts-literal-type").has(n.has(child(["numeric", "string"], matches = not_(r"n$")))))), a).has(a.expression_key.is_(n.expression_key)).emit(n)

def arm2():
    n = field("literal", "literal")
    a = field("value", "literal")
    return select.ast("property-definition").has(field("type-annotation", "ts-type-annotation").has(field("type-annotation", "ts-literal-type").has(n.has(child(["numeric", "string"], matches = not_(r"n$"))))), a).has(a.expression_key.is_(n.expression_key)).emit(n)

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
    ],
    suppress = suppress(["prefer-as-const"]),
)
