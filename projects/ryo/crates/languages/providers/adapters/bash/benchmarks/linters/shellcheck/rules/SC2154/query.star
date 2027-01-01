load("bash/shellcheck/shellcheck-directives.star", "suppress")

def arm0():
    v = child("variable-name", binding_state = "unbound")
    return select.ast("simple-expansion").has(v.has(child("variable-name-lex", matches = r"^[a-z_]"))).emit(v)

QUERY = query(
    arm0(),
    suppress = suppress(["SC2154"]),
)
