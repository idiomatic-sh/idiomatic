load("typescript/oxlint/eslint-directives.star", "suppress")

def arm0():
    n = select.ast("whitespace", capture = r"([\x0b\x0c\u{0085}\u{00a0}\u{1680}\u{180e}\u{2000}-\u{200b}\u{2028}\u{2029}\u{202f}\u{205f}\u{3000}\u{feff}]+)")
    return n.has(n.start.is_(gt(0)))

QUERY = query(
    arm0(),
    suppress = suppress(["no-irregular-whitespace"]),
)
