load("yaml/yamllint/yamllint-directives.star", "suppress")

def arm0():
    c = child("colon")
    return select.ast(["block-mapping-pair", "flow-pair"]).has(c).no(field("key", "flow-node").has(child("alias"))).has(char_len(leading_gap(c)).is_(gt(0)), leading_gap(c).matches(not_(r"\n|\r"))).emit(c)

def arm1():
    c = child("colon")
    return select.ast(["block-mapping-pair", "flow-pair"]).has(c, field("key", "flow-node").has(child("alias"))).has(char_len(leading_gap(c)).is_(gt(1)), leading_gap(c).matches(not_(r"\n|\r"))).emit(c)

def arm2():
    c = child("colon")
    v = field("value", ["block-node", "flow-node"])
    return select.ast(["block-mapping-pair", "flow-pair"]).has(c, v).has(char_len(trailing_gap(c)).is_(gt(1)), c.end_line.is_(v.line)).emit(c)

def arm3():
    q = child("question")
    k = field("key", ["block-node", "flow-node"])
    return select.ast(["block-mapping-pair", "flow-pair"]).has(q, k).has(char_len(trailing_gap(q)).is_(gt(1)), q.end_line.is_(k.line)).emit(q)

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
        arm3(),
    ],
    suppress = suppress(["colons"]),
)
