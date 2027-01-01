load("typescript/oxlint/eslint-directives.star", "suppress")

def arm0():
    n = child("regular-expression", matches = "\\\\")
    return select.ast("literal", starts_with = "/").has(n).has(n.pattern_reference.is_(not_("preceding"))).emit(n)

def arm1():
    n = select.ast(["call-expression", "new-expression"])
    id = field("callee", "identifier", text = "RegExp")
    return n.has(id).has(id.binding_state.is_("builtin"), n.pattern_reference.is_(not_("preceding")))

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress(["no-useless-backreference"]),
)
