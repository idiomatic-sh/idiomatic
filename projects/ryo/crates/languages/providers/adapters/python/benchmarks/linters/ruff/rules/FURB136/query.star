load("python/ruff/noqa-directives.star", "suppress")

def arm0(branch):
    l = field("left")
    r = field("comparators")
    b = field("body")
    o = field("orelse")
    base = select.ast("if-exp").has(field("test", "compare", tag = ["less", "lessequal", "greater", "greaterequal"]).has(l, r.first()).count(field("comparators"), 1), b.first(), o.first())
    if branch == 0:
        return base.has(b.expression_key.is_(l.expression_key), o.expression_key.is_(r.expression_key))
    else:
        return base.has(b.expression_key.is_(r.expression_key), o.expression_key.is_(l.expression_key))

QUERY = query(
    [arm0(branch) for branch in range(2)],
    suppress = suppress(["FURB136"]),
)
