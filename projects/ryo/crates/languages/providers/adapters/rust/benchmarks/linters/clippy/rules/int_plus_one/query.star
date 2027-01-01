def arm0():
    one = child("literal")
    return select.ast("bin-expr", tag = "gteq").has(field("rhs", "bin-expr", tag = "plus").has(one)).has(one.numeric_value.is_(1))

def arm1():
    one = field("rhs", "literal")
    return select.ast("bin-expr", tag = "gteq").has(field("lhs", "bin-expr", tag = "minus").has(one)).has(one.numeric_value.is_(1))

def arm2():
    one = field("expr", "literal")
    return select.ast("bin-expr", tag = "gteq").has(field("lhs", "bin-expr", tag = "plus").has(child("prefix-expr").has(child("minus"), one))).has(one.numeric_value.is_(1))

def arm3():
    one = child("literal")
    return select.ast("bin-expr", tag = "lteq").has(field("lhs", "bin-expr", tag = "plus").has(one)).has(one.numeric_value.is_(1))

def arm4():
    one = field("rhs", "literal")
    return select.ast("bin-expr", tag = "lteq").has(field("rhs", "bin-expr", tag = "minus").has(one)).has(one.numeric_value.is_(1))

def arm5():
    one = field("expr", "literal")
    return select.ast("bin-expr", tag = "lteq").has(field("rhs", "bin-expr", tag = "plus").has(child("prefix-expr").has(child("minus"), one))).has(one.numeric_value.is_(1))

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
        arm3(),
        arm4(),
        arm5(),
    ],
    suppress = suppress_scoped("clippy::int_plus_one,clippy::complexity,clippy::all"),
)
