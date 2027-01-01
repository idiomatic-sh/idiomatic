load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    t = field("target", "name")
    v = field("value", "name")
    return select.ast("for").has(t, field("body", "expr").has(field("value", "yield").has(v))).no(field("orelse"), ancestor("async-function-def", outside = "function-def")).count(field("body"), 1).has(t.expression_key.is_(v.expression_key), t.binding_reads.is_(1), t.binding_writes.is_(0))

def arm1():
    t = field("target", "tuple")
    v = field("value", "tuple")
    return select.ast("for").has(t.no(contains(not_(["name", "tuple"]))), field("body", "expr").has(field("value", "yield").has(v))).no(field("orelse"), ancestor("async-function-def", outside = "function-def")).count(field("body"), 1).has(t.expression_key.is_(v.expression_key))

def arm2(branch):
    n = contains("name")
    base = select.ast("for").has(field("target", "tuple").has(n))
    if branch == 0:
        return base.has(n.binding_reads.is_(gt(1)))
    else:
        return base.has(n.binding_writes.is_(gt(0)))

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    unless = [arm2(branch) for branch in range(2)],
    suppress = suppress(["UP028"]),
)
