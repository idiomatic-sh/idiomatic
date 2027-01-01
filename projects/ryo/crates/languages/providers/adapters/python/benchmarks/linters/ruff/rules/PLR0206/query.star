load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    d = select.ast(["name", "attribute"])
    n = field("name", "identifier")
    return d.has(parent("decorator").has(parent(["function-def", "async-function-def"]).has(n, field("args", "arguments").count(contains("arg", outside = "lambda"), gt(1))))).has(d.qualified_name.is_(["builtins.property", "enum.property", "functools.cached_property", "abc.abstractproperty", "types.DynamicClassAttribute"])).emit(n)

def arm1():
    d = select.ast(["name", "attribute"])
    n = field("name", "identifier")
    return d.has(parent("call").has(parent("decorator").has(parent(["function-def", "async-function-def"]).has(n, field("args", "arguments").count(contains("arg", outside = "lambda"), gt(1)))))).has(d.qualified_name.is_(["builtins.property", "enum.property", "functools.cached_property", "abc.abstractproperty", "types.DynamicClassAttribute"])).emit(n)

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress(["PLR0206"]),
)
