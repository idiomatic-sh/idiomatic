def arm0():
    l = field("lhs", "bin-expr", through = ("paren-expr", "expr"), tag = ["eq2", "l-angle", "r-angle"])
    a = field("lhs")
    b = field("rhs")
    r = field("rhs", "bin-expr", through = ("paren-expr", "expr"), tag = ["eq2", "l-angle", "r-angle"])
    x = field("lhs")
    y = field("rhs")
    return select.ast("bin-expr", tag = "pipe2").has(l.has(a, b), r.has(x, y)).no(parent("paren-expr")).has(l.op.is_(not_(r.op)), a.expression_key.is_(x.expression_key), b.expression_key.is_(y.expression_key), a.expression_pure.is_(1), b.expression_pure.is_(1))

def arm1():
    l = field("lhs", "bin-expr", through = ("paren-expr", "expr"), tag = ["eq2", "l-angle", "r-angle"])
    a = field("lhs")
    b = field("rhs")
    r = field("rhs", "bin-expr", through = ("paren-expr", "expr"), tag = ["eq2", "l-angle", "r-angle"])
    x = field("lhs")
    y = field("rhs")
    return select.ast("paren-expr").has(field("expr", "bin-expr", through = ("paren-expr", "expr"), tag = "pipe2").has(l.has(a, b), r.has(x, y))).no(parent("paren-expr")).has(l.op.is_(not_(r.op)), a.expression_key.is_(x.expression_key), b.expression_key.is_(y.expression_key), a.expression_pure.is_(1), b.expression_pure.is_(1))

def arm2():
    l = field("lhs", "bin-expr", through = ("paren-expr", "expr"), tag = ["neq", "lteq", "gteq"])
    a = field("lhs")
    b = field("rhs")
    r = field("rhs", "bin-expr", through = ("paren-expr", "expr"), tag = ["neq", "lteq", "gteq"])
    x = field("lhs")
    y = field("rhs")
    return select.ast("bin-expr", tag = "amp2").has(l.has(a, b), r.has(x, y)).no(parent("paren-expr")).has(l.op.is_(not_(r.op)), a.expression_key.is_(x.expression_key), b.expression_key.is_(y.expression_key), a.expression_pure.is_(1), b.expression_pure.is_(1))

def arm3():
    l = field("lhs", "bin-expr", through = ("paren-expr", "expr"), tag = ["neq", "lteq", "gteq"])
    a = field("lhs")
    b = field("rhs")
    r = field("rhs", "bin-expr", through = ("paren-expr", "expr"), tag = ["neq", "lteq", "gteq"])
    x = field("lhs")
    y = field("rhs")
    return select.ast("paren-expr").has(field("expr", "bin-expr", through = ("paren-expr", "expr"), tag = "amp2").has(l.has(a, b), r.has(x, y))).no(parent("paren-expr")).has(l.op.is_(not_(r.op)), a.expression_key.is_(x.expression_key), b.expression_key.is_(y.expression_key), a.expression_pure.is_(1), b.expression_pure.is_(1))

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
        arm3(),
    ],
    suppress = suppress_scoped("clippy::double_comparisons,clippy::complexity,clippy::all"),
)
