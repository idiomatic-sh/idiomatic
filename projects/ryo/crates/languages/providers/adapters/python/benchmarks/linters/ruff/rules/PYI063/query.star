load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    n = field("arg", "identifier", starts_with = "__", ends_with = not_("__"))
    return select.ast(["function-def", "async-function-def"]).has(field("args", "arguments").has(contains("arg").has(n, parent("parameter-with-default").no(after("parameter-with-default"), after("star")))).no(field("posonlyargs"), field("posonlyargs", "parameter-with-default"))).no(parent("class-def")).emit(n)

def arm1():
    n = field("arg", "identifier", starts_with = "__", ends_with = not_("__"))
    return select.ast("class-def").has(field("body", ["function-def", "async-function-def"]).has(field("args", "arguments").has(contains("arg").has(n, parent("parameter-with-default").no(after("star")).count(after("parameter-with-default"), 1))).no(field("posonlyargs"), field("posonlyargs", "parameter-with-default")))).emit(n)

def arm2():
    n = field("arg", "identifier", starts_with = "__", ends_with = not_("__"))
    return select.ast("class-def").has(field("body", ["function-def", "async-function-def"]).has(field("args", "arguments").has(contains("arg").has(n, parent("parameter-with-default").no(after("parameter-with-default"), after("star")))).no(field("posonlyargs"), field("posonlyargs", "parameter-with-default")), contains(["name", "attribute"], outside = ["function-def", "async-function-def", "class-def", "lambda"], qualified_name = ["builtins.staticmethod", "abc.abstractstaticmethod"]).has(parent("decorator")))).emit(n)

def arm3():
    fn = field("body", ["function-def", "async-function-def"])
    n = field("arg", "identifier", starts_with = "__", ends_with = not_("__"))
    return select.ast("class-def").has(fn.has(field("args", "arguments").has(contains("arg").has(n, parent("parameter-with-default").no(after("parameter-with-default"), after("star")))).no(field("posonlyargs"), field("posonlyargs", "parameter-with-default")))).has(fn.static_name.is_("__new__")).emit(n)

def arm4():
    d = select.ast(["name", "attribute"])
    n = field("arg", "identifier")
    return d.has(parent("decorator").has(parent(["function-def", "async-function-def"]).has(field("args", "arguments").has(contains("arg").has(n, parent("parameter-with-default").count(after("parameter-with-default"), 1)))))).has(d.qualified_name.is_(["builtins.staticmethod", "abc.abstractstaticmethod"])).emit(n)

def arm5():
    fn = field("body", ["function-def", "async-function-def"])
    n = field("arg", "identifier")
    return select.ast("class-def").has(fn.has(field("args", "arguments").has(contains("arg").has(n, parent("parameter-with-default").count(after("parameter-with-default"), 1))))).has(fn.static_name.is_("__new__")).emit(n)

def arm6():
    d = select.ast(["name", "attribute"])
    fn = parent(["function-def", "async-function-def"])
    n = field("arg", "identifier")
    return d.has(parent("decorator").has(fn.has(field("args", "arguments").has(contains("arg").has(n, parent("parameter-with-default").no(after("parameter-with-default"))))))).has(fn.static_name.is_("__new__"), d.qualified_name.is_("builtins.classmethod")).emit(n)

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
        arm3(),
    ],
    unless = [
        arm4(),
        arm5(),
        arm6(),
    ],
    suppress = suppress(["PYI063"]),
)
