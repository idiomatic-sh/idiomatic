load("typescript/oxlint/eslint-directives.star", "suppress")

def arm0():
    n = child("regular-expression", matches = r"\[")
    return select.ast("literal", starts_with = "/").has(n).has(n.pattern_sequence.is_(["surrogate-pair", "combining-mark", "emoji-modifier", "regional-indicator", "joined-cluster"])).emit(n)

def arm1():
    n = select.ast(["call-expression", "new-expression"])
    id = field("callee", "identifier", text = "RegExp")
    return n.has(id).has(id.binding_state.is_("builtin"), n.pattern_sequence.is_(["surrogate-pair", "combining-mark", "emoji-modifier", "regional-indicator", "joined-cluster"]))

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress(["no-misleading-character-class"]),
)
