load("yaml/yamllint/yamllint-directives.star", "suppress")

def arm0():
    c = select.ast("comma")
    return c.has(char_len(leading_gap(c)).is_(gt(0)))

def arm1():
    c = select.ast("comma")
    return c.has(char_len(trailing_gap(c)).is_(0))

def arm2():
    e = child(["flow-node", "flow-pair"])
    c = prior("comma")
    return select.ast(["flow-sequence", "flow-mapping"]).has(e.has(c)).has(char_len(trailing_gap(c)).is_(gt(1)), trailing_gap(c).matches(not_(r"\n|\r")), e.line.is_(c.end_line), e.start.is_(gt(c.end)), between(c, e).matches(r"^[ \t]+$")).emit(c)

def arm3():
    c = child("comma")
    r = child("r-bracket")
    return select.ast("flow-sequence").has(c, r.last()).has(char_len(trailing_gap(c)).is_(gt(1)), trailing_gap(c).matches(not_(r"\n|\r")), r.line.is_(c.end_line), between(c, r).matches(r"^[ \t]+$")).emit(c)

def arm4():
    c = child("comma")
    r = child("r-brace")
    return select.ast("flow-mapping").has(c, r.last()).has(char_len(trailing_gap(c)).is_(gt(1)), trailing_gap(c).matches(not_(r"\n|\r")), r.line.is_(c.end_line), between(c, r).matches(r"^[ \t]+$")).emit(c)

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
        arm3(),
        arm4(),
    ],
    suppress = suppress(["commas"]),
)
