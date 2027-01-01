load("css/stylelint/stylelint-directives.star", "suppress")

def arm0():
    c = select.ast("comment")
    return c.has(parent(["stylesheet", "block"])).no(next("semicolon-token")).has(c.string_decoded.matches(r"^\**$"))

def arm1():
    c = select.ast("comment")
    return c.has(parent(["stylesheet", "block"])).no(next("semicolon-token")).has(c.string_decoded.matches(not_(r"^[#!]\s")), c.string_decoded.matches(r"^\*+[^\s*]|^[^\s*]|[^\s*]\*+$|[^\s*]$"))

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress(["comment-whitespace-inside"]),
)
