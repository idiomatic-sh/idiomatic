load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    uf = field("value", ["name", "attribute"])
    return select.ast("subscript").has(uf).count(contains("subscript", outside = ["call", "list", "dict", "set", "list-comp", "set-comp", "dict-comp", "generator-exp", "lambda", "unary-op", "compare"]).has(field("value", ["name", "attribute"], qualified_name = ["typing.Literal", "typing_extensions.Literal"])), gt(1)).has(uf.qualified_name.is_(["typing.Union", "typing_extensions.Union"]))

def arm1():
    uf = field("value", ["name", "attribute"])
    return select.ast(["bin-op", "subscript"]).has(parent("subscript").has(uf)).has(uf.qualified_name.is_(["typing.Union", "typing_extensions.Union"]))

def arm2():
    uf = field("value", ["name", "attribute"])
    return select.ast(["bin-op", "subscript"]).has(parent("tuple").has(parent("subscript").has(uf))).has(uf.qualified_name.is_(["typing.Union", "typing_extensions.Union"]))

QUERY = query(
    [
        select.ast("bin-op", tag = "vbar").count(contains("subscript", outside = ["call", "list", "dict", "set", "list-comp", "set-comp", "dict-comp", "generator-exp", "lambda", "unary-op", "compare"]).has(field("value", ["name", "attribute"], qualified_name = ["typing.Literal", "typing_extensions.Literal"])), gt(1)),
        arm0(),
    ],
    unless = [
        select.ast(["bin-op", "subscript"]).has(parent("bin-op", tag = "vbar")),
        arm1(),
        arm2(),
    ],
    suppress = suppress(["PYI030"]),
)
