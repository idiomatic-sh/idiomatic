load("bash/shellcheck/shellcheck-directives.star", "suppress")

def arm0():
    s = field("value", "string")
    return select.ast("simple-expansion").has(child("variable-name", binding_access = "read").has(declaration("variable-assignment").has(s.has(s.string_decoded.matches(r"'")))), parent("command"))

QUERY = query(
    arm0(),
    suppress = suppress(["SC2090"]),
)
