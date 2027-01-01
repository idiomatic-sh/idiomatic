load("typescript/oxlint/eslint-directives.star", "suppress")

def arm0():
    b = field("test")
    n = field("test", expression_key = b.expression_key)
    return select.ast("switch-case").has(b, after("switch-case").has(n).first()).emit(n).keyed(b)

QUERY = query(
    arm0(),
    suppress = suppress(["no-duplicate-case"]),
)
