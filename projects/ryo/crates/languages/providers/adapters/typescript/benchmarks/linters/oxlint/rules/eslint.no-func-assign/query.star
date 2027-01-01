load("typescript/oxlint/eslint-directives.star", "suppress")

def arm0():
    n = field("left", "identifier")
    d = child("identifier-token")
    return select.ast(["assignment-expression", "for-in-statement", "for-of-statement"]).has(n.has(d)).has(d.binding_declaration.is_(not_("")), n.binding_kind.is_("function"), n.binding_access.is_(not_("read"))).emit(n).keyed(d)

def arm1():
    n = field("argument", "identifier")
    d = child("identifier-token")
    return select.ast("update-expression").has(n.has(d)).has(d.binding_declaration.is_(not_("")), n.binding_kind.is_("function"), n.binding_access.is_(not_("read"))).emit(n).keyed(d)

def arm2():
    n = contains("identifier")
    d = child("identifier-token")
    return select.ast("assignment-expression").has(field("left", ["array-pattern", "object-pattern"]).has(n.has(d))).has(d.binding_declaration.is_(not_("")), n.binding_kind.is_("function"), n.binding_access.is_(not_("read"))).emit(n).keyed(d)

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
    ],
    suppress = suppress(["no-func-assign"]),
)
