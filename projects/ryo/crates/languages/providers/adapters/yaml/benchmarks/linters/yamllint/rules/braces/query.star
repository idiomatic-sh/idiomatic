load("yaml/yamllint/yamllint-directives.star", "suppress")

def arm0():
    l = child("l-brace")
    e = child(["flow-pair", "flow-node"])
    return select.ast("flow-mapping").has(l, e.first()).has(char_len(trailing_gap(l)).is_(gt(0)), l.end_line.is_(e.line)).emit(l)

def arm1():
    l = child("l-brace")
    r = child("r-brace")
    return select.ast("flow-mapping").has(l.first(), r.last()).no(child("flow-pair"), child("flow-node")).has(char_len(trailing_gap(l)).is_(gt(0)), l.end_line.is_(r.line)).emit(l)

def arm2():
    r = child("r-brace")
    return select.ast("flow-mapping").has(r, child(["flow-pair", "flow-node"]).last()).has(char_len(leading_gap(r)).is_(gt(0)), leading_gap(r).matches(not_(r"\n|\r"))).emit(r)

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
    ],
    suppress = suppress(["braces"]),
)
