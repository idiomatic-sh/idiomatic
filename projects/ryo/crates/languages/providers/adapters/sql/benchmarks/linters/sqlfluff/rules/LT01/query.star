load("sql/sqlfluff/sqlfluff-directives.star", "suppress")

def arm0():
    t = select.ast(["comma", "semi-colon", "r-paren"])
    return t.has(char_len(leading_gap(t)).is_(gt(0)), leading_gap(t).matches(not_(r"\n|\r")))

def arm1():
    lp = select.ast("l-paren")
    return lp.has(char_len(trailing_gap(lp)).is_(gt(0)), trailing_gap(lp).matches(not_(r"\n|\r")))

def arm2():
    c = select.ast("comma")
    return c.has(char_len(trailing_gap(c)).is_(0))

def arm3():
    t = select.ast(["keyword", "ident", "quoted-ident", "number", "l-paren", "single-quoted-string"])
    return t.has(t.start.is_(gt(char_len(leading_gap(t)))), char_len(leading_gap(t)).is_(gt(1)), leading_gap(t).matches(not_(r"\n|\r")))

def arm4(branch):
    l = field("left")
    r = field("right")
    op = child(["eq", "neq", "lt", "gt", "lt-eq", "gt-eq", "plus", "minus", "mul", "div", "mod", "string-concat"])
    base = select.ast("binary-expr").has(l, r, op).has(op.start.is_(ge(l.end)), op.end.is_(le(r.start)))
    if branch == 0:
        return base.has(char_len(leading_gap(op)).is_(0)).emit(op)
    elif branch == 1:
        return base.has(char_len(trailing_gap(op)).is_(0)).emit(op)
    else:
        return base.has(char_len(leading_gap(op)).is_(gt(1)), leading_gap(op).matches(not_(r"\n|\r"))).emit(op)

QUERY = query(
    [select.line(outside = "string-lit", capture = r"([ \t]+)$"), arm0(), arm1(), arm2(), arm3()] + [arm4(branch) for branch in range(3)],
    suppress = suppress(["LT01"]),
)
