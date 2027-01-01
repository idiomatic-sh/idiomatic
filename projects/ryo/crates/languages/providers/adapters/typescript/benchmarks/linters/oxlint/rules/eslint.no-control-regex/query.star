load("typescript/oxlint/eslint-directives.star", "suppress")

def arm0():
    n = child("regular-expression", matches = "\\\\")
    return select.ast("literal", starts_with = "/").has(n).has(n.pattern_character.matches(r"^((hex|unicode|octal 1) U\+00[01][0-9A-F]|octal [23] U\+0000)$")).emit(n).emit_first()

def arm1():
    n = select.ast(["call-expression", "new-expression"])
    id = field("callee", "identifier", text = "RegExp")
    return n.has(id).has(id.binding_state.is_("builtin"), n.pattern_character.matches(r"^((hex|unicode|octal 1) U\+00[01][0-9A-F]|octal [23] U\+0000)$")).emit_first()

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress(["no-control-regex"]),
)
