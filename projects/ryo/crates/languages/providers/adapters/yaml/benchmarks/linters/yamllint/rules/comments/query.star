load("yaml/yamllint/yamllint-directives.star", "suppress")

def arm0(branch):
    c = select.ast("comment", matches = r"^#+[^ #\r\n]")
    base = c
    if branch == 0:
        return base.has(c.start.is_(gt(0)))
    else:
        return base.has(c.text.matches(not_(r"^#!")))

def arm1():
    c = select.ast("comment")
    return c.has(c.start.is_(gt(char_len(leading_gap(c)))), leading_gap(c).matches(not_(r"\n|\r")), char_len(leading_gap(c)).is_(lt(2)))

QUERY = query(
    [arm0(branch) for branch in range(2)] + [arm1()],
    suppress = suppress(["comments"]),
)
