load("python/ruff/noqa-directives.star", "suppress")

FN_KINDS = ["function-def", "async-function-def"]
SCOPE_OUT = ["function-def", "async-function-def", "class-def", "lambda"]
STATIC_DECS = ["builtins.staticmethod", "builtins.classmethod", "abc.abstractstaticmethod", "abc.abstractclassmethod"]

def arm0():
    fn = nearest(FN_KINDS, outside = ["class-def", "lambda"])
    return select.ast("raise").has(fn).no(field("exc"), ancestor("except-handler", outside = SCOPE_OUT)).has(fn.static_name.is_(not_("__exit__")))

def arm1():
    fn = nearest(FN_KINDS, outside = ["class-def", "lambda"])
    return select.ast("raise").has(fn.no(ancestor("class-def"))).no(field("exc"), ancestor("except-handler", outside = SCOPE_OUT)).has(fn.static_name.is_("__exit__"))

def arm2():
    fn = nearest(FN_KINDS, outside = ["class-def", "lambda"])
    return select.ast("raise").has(fn.has(ancestor(["function-def", "async-function-def", "lambda"], outside = "class-def"))).no(field("exc"), ancestor("except-handler", outside = SCOPE_OUT)).has(fn.static_name.is_("__exit__"))

def arm3():
    r = contains("raise", outside = SCOPE_OUT + ["except-handler"]).no(field("exc"))
    return select.ast(FN_KINDS).has(
        field("name", "identifier", text = "__exit__"),
        field("decorator-list", "decorator").has(child(["name", "attribute"], qualified_name = STATIC_DECS)).first(),
        r,
    ).emit(r)

def arm4():
    r = contains("raise", outside = SCOPE_OUT + ["except-handler"]).no(field("exc"))
    return select.ast(FN_KINDS).has(
        field("name", "identifier", text = "__exit__"),
        field("decorator-list", "decorator").has(child("call").has(field("func", ["name", "attribute"], qualified_name = STATIC_DECS))).first(),
        r,
    ).emit(r)

QUERY = query(
    [
        select.ast("raise").no(field("exc"), ancestor("except-handler", outside = SCOPE_OUT), ancestor(FN_KINDS)),
        arm0(),
        arm1(),
        arm2(),
        arm3(),
        arm4(),
        select.ast("raise").has(nearest("class-def", outside = ["function-def", "async-function-def", "lambda"])).no(field("exc"), ancestor("except-handler", outside = SCOPE_OUT)),
    ],
    suppress = suppress(["PLE0704"]),
)
