load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    x = field("type", ["constant", "set", "dict", "bool-op", "list"])
    return select.ast("except-handler").has(x).emit(x)

def arm1():
    x = contains(["constant", "set", "dict", "bool-op", "list", "tuple"], outside = ["call", "subscript", "attribute", "list-comp", "set-comp", "dict-comp", "generator-exp", "unary-op", "compare", "if-exp", "lambda", "named-expr", "await", "yield", "yield-from"])
    return select.ast("except-handler").has(field("type", ["tuple", "bin-op", "starred"]).has(x)).emit(x)

def arm2():
    x = contains("tuple", outside = ["call", "subscript", "attribute", "list-comp", "set-comp", "dict-comp", "generator-exp", "unary-op", "compare", "if-exp", "lambda", "named-expr", "await", "yield", "yield-from"])
    return select.ast("except-handler").has(field("type", ["tuple", "bin-op", "starred"]).has(x.has(parent(["bin-op", "starred"])))).emit(x)

def arm3():
    x = contains("list", outside = ["call", "subscript", "attribute", "list-comp", "set-comp", "dict-comp", "generator-exp", "unary-op", "compare", "if-exp", "lambda", "named-expr", "await", "yield", "yield-from"])
    return select.ast("except-handler").has(field("type", ["tuple", "bin-op", "starred"]).has(x.has(parent("starred")))).emit(x)

def arm4():
    t = field("type", ["tuple", "bin-op", "starred"])
    c = ancestor(["tuple", "list", "set", "dict", "bool-op"])
    x = contains(["constant", "set", "dict", "bool-op", "list", "tuple"])
    return select.ast("except-handler").has(t.has(x.has(c.no(parent(["bin-op", "starred"]))))).has(c.start.is_(gt(t.start))).emit(x)

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    unless = [
        arm2(),
        arm3(),
        arm4(),
    ],
    suppress = suppress(["B030"]),
)
