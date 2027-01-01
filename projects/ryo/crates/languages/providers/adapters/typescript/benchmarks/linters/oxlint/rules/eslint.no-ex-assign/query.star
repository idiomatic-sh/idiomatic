load("typescript/oxlint/eslint-directives.star", "suppress")

def arm0():
    n = field("left", "identifier")
    return select.ast(["assignment-expression", "for-in-statement", "for-of-statement"]).has(n).has(n.binding_kind.is_("catch"), n.binding_access.is_(not_("read"))).emit(n)

def arm1():
    n = field("argument", "identifier")
    return select.ast("update-expression").has(n).has(n.binding_kind.is_("catch"), n.binding_access.is_(not_("read"))).emit(n)

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress(["no-ex-assign"]),
)
