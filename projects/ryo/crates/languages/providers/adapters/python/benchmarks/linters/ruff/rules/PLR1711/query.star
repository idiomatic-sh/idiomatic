load("python/ruff/noqa-directives.star", "suppress")

FN_KINDS = ["function-def", "async-function-def"]
FN_OUTSIDE = ["function-def", "async-function-def", "class-def", "lambda"]

def arm0():
    r = field("body", "return").no(field("value"), before())
    return select.ast(FN_KINDS).count(field("body"), gt(1)).no(
        field("returns", not_("constant")),
        field("returns", "constant", text = not_("None")),
    ).has(r).emit(r)

def arm1():
    r = field("body", "return").has(field("value", "constant", text = "None")).no(before())
    return select.ast(FN_KINDS).count(field("body"), gt(1)).no(
        field("returns", not_("constant")),
        field("returns", "constant", text = not_("None")),
    ).has(r).emit(r)

def unless_docstring_only():
    r = field("body", "return").no(before())
    return select.ast(FN_KINDS).count(field("body"), 2).has(
        field("body", "expr").has(field("value", "constant").has(child("string-part"))).first(),
        r,
    ).emit(r)

def unless_earlier_return():
    r1 = field("body", "return").first()
    r2 = field("body", "return").no(before())
    return select.ast(FN_KINDS).has(r1, r2).has(r1.start.is_(lt(r2.start))).emit(r2)

def unless_nested_return():
    r = field("body", "return").no(before())
    return select.ast(FN_KINDS).has(
        field("body", not_(FN_OUTSIDE)).has(contains("return", outside = FN_OUTSIDE)),
        r,
    ).emit(r)

QUERY = query(
    [arm0(), arm1()],
    unless = [unless_docstring_only(), unless_earlier_return(), unless_nested_return()],
    suppress = suppress(["PLR1711"]),
)
