load("python/ruff/noqa-directives.star", "suppress")

FN_KINDS = ["function-def", "async-function-def"]
SDM = "functools.singledispatchmethod"

def arm0():
    d = parent("decorator")
    return select.ast(["name", "attribute"], qualified_name = SDM).has(
        d.has(parent(FN_KINDS)),
    ).emit(d)

def arm1():
    d = parent("decorator")
    return select.ast("call").has(
        field("func", ["name", "attribute"], qualified_name = SDM).first(),
        d.has(parent(FN_KINDS)),
    ).emit(d)

def arm2():
    d = parent("decorator")
    return select.ast(["name", "attribute"], qualified_name = SDM).has(
        d.has(parent(FN_KINDS).has(ancestor("class-def")).no(ancestor(["function-def", "async-function-def", "lambda"], outside = "class-def"))),
    ).emit(d)

def arm3():
    d = parent("decorator")
    return select.ast("call").has(
        field("func", ["name", "attribute"], qualified_name = SDM).first(),
        d.has(parent(FN_KINDS).has(ancestor("class-def")).no(ancestor(["function-def", "async-function-def", "lambda"], outside = "class-def"))),
    ).emit(d)

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    unless = [
        arm2(),
        arm3(),
    ],
    suppress = suppress(["PLE1520"]),
)
