load("python/ruff/noqa-directives.star", "suppress")

def sorted_call(sf):
    return field("value", "call").has(sf).no(
        child("call-arguments", text = "()"),
        child("call-arguments").count(child(not_("keyword")), gt(1)),
        child("call-arguments").has(child("keyword").no(after())),
        child("call-arguments").has(child("keyword").no(field("arg"))),
        child("call-arguments").has(child("keyword").has(field("arg", "identifier", static_name = not_(["key", "reverse"])))),
        child("call-arguments").has(child("keyword").has(field("arg", "identifier", static_name = "reverse"), field("value", not_("constant")).first())),
        child("call-arguments").has(child("keyword").has(field("arg", "identifier", static_name = "reverse"), field("value", "constant", text = not_(["True", "False"])).first())),
    ).first()

def arm0():
    sf = field("func", ["name", "attribute"])
    z = field("slice", "constant")
    return select.ast("subscript").has(sorted_call(sf), z).has(sf.qualified_name.is_("builtins.sorted"), z.numeric_float.is_(0), z.numeric_value.is_(0))

def arm1():
    sf = field("func", ["name", "attribute"])
    o = field("operand", "constant")
    return select.ast("subscript").has(sorted_call(sf), field("slice", "unary-op", tag = "minus").has(o)).has(sf.qualified_name.is_("builtins.sorted"), o.numeric_float.is_(0), o.numeric_value.is_(1))

def arm2():
    sub = field("targets", "subscript")
    sf = field("func", ["name", "attribute"], qualified_name = "builtins.sorted")
    return select.ast(["assign", "delete"]).has(sub.has(field("value", "call").has(sf).first())).emit(sub)

def arm3():
    sub = field("target", "subscript")
    sf = field("func", ["name", "attribute"], qualified_name = "builtins.sorted")
    return select.ast(["for", "async-for", "comprehension", "aug-assign", "ann-assign"]).has(sub.has(field("value", "call").has(sf).first())).emit(sub)

def arm4():
    sub = field("optional-vars", "subscript")
    sf = field("func", ["name", "attribute"], qualified_name = "builtins.sorted")
    return select.ast("withitem").has(sub.has(field("value", "call").has(sf).first())).emit(sub)

def arm5():
    sub = contains("subscript", outside = ["attribute", "call"])
    sf = field("func", ["name", "attribute"])
    return select.ast(["assign", "delete"]).has(field("targets", ["tuple", "list", "starred"]).has(sub.has(field("value", "call").has(sf).first()))).has(sf.qualified_name.is_("builtins.sorted")).emit(sub)

def arm6():
    sub = contains("subscript", outside = ["attribute", "call"])
    sf = field("func", ["name", "attribute"])
    return select.ast(["for", "async-for", "comprehension"]).has(field("target", ["tuple", "list", "starred"]).has(sub.has(field("value", "call").has(sf).first()))).has(sf.qualified_name.is_("builtins.sorted")).emit(sub)

def arm7():
    sub = contains("subscript", outside = ["attribute", "call"])
    sf = field("func", ["name", "attribute"])
    return select.ast("withitem").has(field("optional-vars", ["tuple", "list", "starred"]).has(sub.has(field("value", "call").has(sf).first()))).has(sf.qualified_name.is_("builtins.sorted")).emit(sub)

QUERY = query(
    [arm0(), arm1()],
    unless = [arm2(), arm3(), arm4(), arm5(), arm6(), arm7()],
    suppress = suppress(["FURB192"]),
)
