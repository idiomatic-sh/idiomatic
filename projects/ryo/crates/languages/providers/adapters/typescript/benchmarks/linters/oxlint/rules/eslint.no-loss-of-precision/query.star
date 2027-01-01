load("typescript/oxlint/eslint-directives.star", "suppress")

def arm0():
    n = select.ast("literal", starts_with = not_(["\\x22", "'", "/"]), text = not_(["true", "false", "null", "0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10"]))
    return n.has(n.numeric_exact.is_(0))

QUERY = query(
    arm0(),
    suppress = suppress(["no-loss-of-precision"]),
)
