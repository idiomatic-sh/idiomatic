load("yaml/yamllint/yamllint-directives.star", "suppress")

def arm0():
    l = child("l-bracket")
    e = child(["flow-node", "flow-pair"])
    return select.ast("flow-sequence").has(l, e.first()).has(char_len(trailing_gap(l)).is_(gt(0)), l.end_line.is_(e.line)).emit(l)

def arm1():
    l = child("l-bracket")
    r = child("r-bracket")
    return select.ast("flow-sequence").has(l.first(), r.last()).no(child("flow-node"), child("flow-pair")).has(char_len(trailing_gap(l)).is_(gt(0)), l.end_line.is_(r.line)).emit(l)

def arm2():
    r = child("r-bracket")
    return select.ast("flow-sequence").has(r, child(["flow-node", "flow-pair"]).last()).has(char_len(leading_gap(r)).is_(gt(0)), leading_gap(r).matches(not_(r"\n|\r"))).emit(r)

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
    ],
    suppress = suppress(["brackets"]),
)
