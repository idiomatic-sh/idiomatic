load("python/ruff/noqa-directives.star", "suppress")

NON_INSTANCE_DECS = [
    "builtins.staticmethod",
    "builtins.classmethod",
    "abc.abstractstaticmethod",
    "abc.abstractclassmethod",
]

def arm0():
    fn = select.ast(["function-def", "async-function-def"])
    r = field("body", "return")
    return fn.has(nearest("class-def", outside = ["function-def", "async-function-def", "lambda"]), r.has(field("value", not_("constant")))).no(field("decorator-list", "decorator").has(child(["name", "attribute"], qualified_name = NON_INSTANCE_DECS)), field("decorator-list", "decorator").has(child("call").has(field("func", ["name", "attribute"], qualified_name = NON_INSTANCE_DECS)))).has(fn.static_name.is_("__init__")).emit(r)

def arm1():
    fn = select.ast(["function-def", "async-function-def"])
    r = contains("return", outside = ["function-def", "async-function-def", "class-def", "lambda"])
    return fn.has(nearest("class-def", outside = ["function-def", "async-function-def", "lambda"]), field("body", not_(["function-def", "async-function-def", "class-def", "lambda"])).has(r.has(field("value", not_("constant"))))).no(field("decorator-list", "decorator").has(child(["name", "attribute"], qualified_name = NON_INSTANCE_DECS)), field("decorator-list", "decorator").has(child("call").has(field("func", ["name", "attribute"], qualified_name = NON_INSTANCE_DECS)))).has(fn.static_name.is_("__init__")).emit(r)

def arm2():
    fn = select.ast(["function-def", "async-function-def"])
    r = field("body", "return")
    return fn.has(nearest("class-def", outside = ["function-def", "async-function-def", "lambda"]), r.has(field("value", "constant", text = not_("None")))).no(field("decorator-list", "decorator").has(child(["name", "attribute"], qualified_name = NON_INSTANCE_DECS)), field("decorator-list", "decorator").has(child("call").has(field("func", ["name", "attribute"], qualified_name = NON_INSTANCE_DECS)))).has(fn.static_name.is_("__init__")).emit(r)

def arm3():
    fn = select.ast(["function-def", "async-function-def"])
    r = contains("return", outside = ["function-def", "async-function-def", "class-def", "lambda"])
    return fn.has(nearest("class-def", outside = ["function-def", "async-function-def", "lambda"]), field("body", not_(["function-def", "async-function-def", "class-def", "lambda"])).has(r.has(field("value", "constant", text = not_("None"))))).no(field("decorator-list", "decorator").has(child(["name", "attribute"], qualified_name = NON_INSTANCE_DECS)), field("decorator-list", "decorator").has(child("call").has(field("func", ["name", "attribute"], qualified_name = NON_INSTANCE_DECS)))).has(fn.static_name.is_("__init__")).emit(r)

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
        arm3(),
    ],
    suppress = suppress(["PLE0101"]),
)
