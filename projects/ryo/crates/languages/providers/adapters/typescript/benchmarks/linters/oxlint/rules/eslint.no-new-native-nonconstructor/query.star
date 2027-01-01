load("typescript/oxlint/eslint-directives.star", "suppress")

def arm0():
    n = child("keyword", text = "new")
    c = field("callee", "identifier")
    return select.ast("new-expression").has(n, c.has(child("identifier-token", text = ["Symbol", "BigInt"])).no(prev("punctuator", text = "("))).has(c.binding_state.is_("builtin")).emit(n)

QUERY = query(
    arm0(),
    suppress = suppress(["no-new-native-nonconstructor"]),
)
