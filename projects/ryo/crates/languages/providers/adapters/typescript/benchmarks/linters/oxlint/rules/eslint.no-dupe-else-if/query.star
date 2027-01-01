load("typescript/oxlint/eslint-directives.star", "suppress")

def arm0():
    n = field("test")
    b = field("test")
    return select.ast("if-statement").has(field("alternate", "if-statement"), n, field("alternate", "if-statement", through = ("if-statement", "alternate")).has(b)).count(child("punctuator", text = "("), 1).has(n.expression_key.is_(b.expression_key)).emit(n)

def arm1():
    n = field("test")
    b = field("test")
    return select.ast("if-statement").has(n, field("alternate", "if-statement").has(field("alternate", "if-statement").has(b))).count(child("punctuator", text = "("), 1).has(n.expression_key.is_(b.expression_key)).emit(n)

def arm2():
    x = field("test")
    y = field("test")
    a = child("punctuator", text = "(")
    b = child("punctuator", text = ")")
    return select.ast("if-statement").count(child("punctuator", text = "("), gt(1)).has(x, field("alternate", "if-statement").has(y), a.last(), b.first()).has(x.expression_key.is_(y.expression_key)).emit(a).span(a, b)

def arm3():
    n = field("test", "logical-expression")
    a = child()
    b = field("test")
    return select.ast("if-statement").has(n.has(a, field("operator", "punctuator", text = "||")), field("alternate", "if-statement").has(b)).has(a.expression_key.is_(b.expression_key)).emit(n)

def arm4():
    n = field("test")
    b = child()
    return select.ast("if-statement").has(n, field("alternate", "if-statement").has(field("test", "logical-expression").has(b, field("operator", "punctuator", text = "&&")))).has(n.expression_key.is_(b.expression_key)).emit(n)

def arm5():
    n = field("test", "logical-expression")
    a = field("left")
    b = field("right")
    l = field("operator", "punctuator")
    c = field("left")
    e = field("right")
    r = field("operator", "punctuator")
    return select.ast("if-statement").has(n.has(a, b, l), field("alternate", "if-statement").has(field("test", "logical-expression").has(c, e, r))).has(a.expression_key.is_(e.expression_key), b.expression_key.is_(c.expression_key), l.text.is_(r.text)).emit(n)

def arm6():
    n = field("test")
    b = field("test")
    x = field("left")
    y = field("right")
    return select.ast("if-statement").has(n, field("alternate", "if-statement").has(b, field("alternate", "if-statement").has(field("test", "logical-expression").has(x, y, field("operator", "punctuator", text = "||"))))).has(n.expression_key.is_(x.expression_key), b.expression_key.is_(y.expression_key)).emit(n)

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
        arm3(),
        arm4(),
        arm5(),
        arm6(),
    ],
    suppress = suppress(["no-dupe-else-if"]),
)
