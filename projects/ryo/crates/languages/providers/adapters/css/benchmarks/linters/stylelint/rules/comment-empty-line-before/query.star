load("css/stylelint/stylelint-directives.star", "suppress")

def arm0():
    c = select.ast("comment")
    b = parent("block")
    return c.has(b, prev("whitespace-token").has(prev("{-token"))).has(c.string_decoded.matches(not_(r"^\s*stylelint-")), (c.line - b.line).is_(ge(2)))

def arm1():
    c = select.ast("comment")
    v_prev = prev(["qualified-rule", "at-rule", "declaration"])
    return c.has(parent(["stylesheet", "block"]), prev("whitespace-token").has(v_prev)).has(c.string_decoded.matches(not_(r"^\s*stylelint-")), c.line.is_(gt(v_prev.end_line)), (c.line - v_prev.end_line).is_(lt(2)))

def arm2():
    c = select.ast("comment")
    semi = prev("semicolon-token")
    return c.has(parent("block"), prev("whitespace-token").has(semi)).has(c.string_decoded.matches(not_(r"^\s*stylelint-")), c.line.is_(gt(semi.end_line)), (c.line - semi.end_line).is_(lt(2)))

def arm3():
    c = select.ast("comment")
    pc = prev("comment")
    return c.has(parent(["stylesheet", "block"]), prev("whitespace-token").has(pc)).has(c.string_decoded.matches(not_(r"^\s*stylelint-")), c.line.is_(gt(pc.end_line)), (c.line - pc.end_line).is_(lt(2)))

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
        arm3(),
    ],
    suppress = suppress(["comment-empty-line-before"]),
)
