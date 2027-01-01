load("css/stylelint/stylelint-directives.star", "suppress")

def arm0():
    c = select.ast("comment")
    return c.has(c.string_decoded.matches(r"^\s*$"))

QUERY = query(
    arm0(),
    suppress = suppress(["comment-no-empty"]),
)
