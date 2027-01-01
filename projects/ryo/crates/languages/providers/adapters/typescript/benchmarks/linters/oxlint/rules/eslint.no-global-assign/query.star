load("typescript/oxlint/eslint-directives.star", "suppress")

def arm0():
    n = field("left", "identifier")
    return select.ast(["assignment-expression", "for-in-statement", "for-of-statement"]).has(n).has(n.binding_state.is_("builtin"), n.binding_access.is_(not_("read"))).emit(n)

def arm1():
    n = field("argument", "identifier")
    return select.ast("update-expression").has(n).has(n.binding_state.is_("builtin"), n.binding_access.is_(not_("read"))).emit(n)

def arm2():
    n = contains("identifier")
    return select.ast("assignment-expression").has(field("left", ["array-pattern", "object-pattern"]).has(n)).has(n.binding_state.is_("builtin"), n.binding_access.is_(not_("read"))).emit(n)

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
    ],
    suppress = suppress(["no-global-assign"]),
)
