load("python/ruff/noqa-directives.star", "suppress")

def arm0(branch):
    l = field("left")
    r = field("comparators")
    t = field("targets")
    v = field("value")
    base = select.ast("if").has(field("test", "compare", tag = ["less", "lessequal", "greater", "greaterequal"]).has(l, r.first()).count(field("comparators"), 1), field("body", "assign").has(t.first(), v.first()).count(field("targets"), 1).first()).no(field("orelse"), field("orelse", "elif-else-clause")).count(field("body"), 1)
    if branch == 0:
        return base.has(t.expression_key.is_(l.expression_key), v.expression_key.is_(r.expression_key))
    else:
        return base.has(t.expression_key.is_(r.expression_key), v.expression_key.is_(l.expression_key))

QUERY = query(
    [arm0(branch) for branch in range(2)],
    suppress = suppress(["PLR1730"]),
)
