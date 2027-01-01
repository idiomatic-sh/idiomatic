load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    z = field("slice", "constant")
    return select.ast("subscript").has(field("value", "list-comp"), z).has(z.numeric_float.is_(0), z.numeric_value.is_(0))

def arm1():
    z = field("slice", "constant")
    return select.ast("subscript").has(field("value", "list").has(field("elts", "starred")).count(field("elts"), 1), z).has(z.numeric_float.is_(0), z.numeric_value.is_(0))

def arm2():
    z = field("slice", "constant")
    return select.ast("subscript").has(field("value", "call").has(field("func", ["name", "attribute"], qualified_name = ["builtins.list", "builtins.tuple"]), child("call-arguments").has(child(not_("keyword")).no(after(), before(not_("keyword"))).first()).first()), z).has(z.numeric_float.is_(0), z.numeric_value.is_(0))

def arm3():
    a = field("func", "attribute")
    z = contains("constant", outside = "call")
    return select.ast("call").has(a.has(field("value", "list-comp")), z.has(parent("call-arguments")).no(after(), before())).has(a.static_name.is_("pop"), z.numeric_float.is_(0), z.numeric_value.is_(0))

def arm4():
    a = field("func", "attribute")
    z = contains("constant", outside = "call")
    return select.ast("call").has(a.has(field("value", "list").has(field("elts", "starred")).count(field("elts"), 1)), z.has(parent("call-arguments")).no(after(), before())).has(a.static_name.is_("pop"), z.numeric_float.is_(0), z.numeric_value.is_(0))

def arm5():
    a = field("func", "attribute")
    z = child("constant")
    return select.ast("call").has(a.has(field("value", "call").has(field("func", ["name", "attribute"], qualified_name = ["builtins.list", "builtins.tuple"]), child("call-arguments").has(child(not_("keyword")).no(after(), before(not_("keyword"))).first()).first())), child("call-arguments").has(z.no(after(), before()).first()).first()).has(a.static_name.is_("pop"), z.numeric_float.is_(0), z.numeric_value.is_(0))

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
        arm3(),
        arm4(),
        arm5(),
    ],
    suppress = suppress(["RUF015"]),
)
