load("typescript/oxlint/eslint-directives.star", "suppress")

def arm0():
    a = field("left", ["identifier", "member-expression"])
    n = field("right", ["identifier", "member-expression"])
    return select.ast("assignment-expression", op = ["=", "||=", "&&=", "??="]).has(a.no(child("punctuator", text = "[")), n).has(a.expression_key.is_(n.expression_key)).emit(n)

def arm1():
    n = field("elements", ["identifier", "member-expression"])
    a = field("elements", ["identifier", "member-expression"], expression_key = n.expression_key)
    return select.ast("assignment-expression").has(
        field("right", "array-expression").has(n),
        field("left", "array-pattern").has(a.first()),
    ).has(a.field_index.is_(n.field_index), a.expression_pure.is_(1)).emit(n)

def arm2():
    n = field("key", "identifier")
    a = field("key", "identifier", text = n.text)
    return select.ast("assignment-expression").has(
        field("right", "object-expression").has(field("properties", "property").has(n)),
        field("left", "object-pattern").has(field("properties", "property").has(a).first()),
    ).emit(n)

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
    ],
    suppress = suppress(["no-self-assign"]),
)
