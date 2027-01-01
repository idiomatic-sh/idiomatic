load("css/stylelint/stylelint-directives.star", "suppress")

QUERY = query(
    select.line(matches = r"[\x{000B}\x{000C}\x{0085}\x{00A0}\x{1680}\x{180E}\x{2000}-\x{200B}\x{2028}\x{2029}\x{202F}\x{205F}\x{3000}]"),
    suppress = suppress(["no-irregular-whitespace"]),
)
