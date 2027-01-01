load("bash/shellcheck/shellcheck-directives.star", "suppress")

NUM_OPS = [
    "-eq",
    "-ne",
    "-lt",
    "-le",
    "-gt",
    "-ge",
]

def arm0():
    rhs = field("right", "string")
    return select.ast("binary-expression").has(field("operator", "test-operator", static_name = NUM_OPS), rhs.has(rhs.string_decoded.matches(r"^[A-Za-z_][A-Za-z0-9_]*$")).no(child(["simple-expansion", "expansion", "command-substitution", "arithmetic-expansion"]))).emit(rhs)

def arm1():
    rhs = field("right", "word")
    return select.ast("binary-expression").has(field("operator", "test-operator", static_name = NUM_OPS), rhs.has(rhs.static_name.matches(r"^[A-Za-z_][A-Za-z0-9_]*$"))).emit(rhs)

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress(["SC2170"]),
)
