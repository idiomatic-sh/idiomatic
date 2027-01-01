load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    a = field("annotation", ["name", "attribute"])
    fn = parent(["function-def", "async-function-def"])
    return select.ast("arg").has(a, parent("arguments").has(fn.has(ancestor("class-def")))).no(after("parameter-with-default"), before("arg"), before("parameter-with-default")).count(after("arg"), 1).has(fn.static_name.is_(["__eq__", "__ne__"]), a.qualified_name.is_(["typing.Any", "typing_extensions.Any"])).emit(a)

def arm1():
    a = select.ast(["name", "attribute"])
    fn = parent(["function-def", "async-function-def"])
    return a.has(parent("arg").has(parent("parameter-with-default").has(parent("arguments").has(fn.has(ancestor("class-def")))).no(after("parameter-with-default"), before("arg"), before("parameter-with-default")).count(after("arg"), 1))).has(fn.static_name.is_(["__eq__", "__ne__"]), a.qualified_name.is_(["typing.Any", "typing_extensions.Any"]))

def arm2():
    a = select.ast(["name", "attribute"])
    fn = parent(["function-def", "async-function-def"])
    return a.has(parent("arg").has(parent("parameter-with-default").has(parent("arguments").has(fn.has(ancestor("class-def")))).no(after("arg"), before("arg"), before("parameter-with-default")).count(after("parameter-with-default"), 1))).has(fn.static_name.is_(["__eq__", "__ne__"]), a.qualified_name.is_(["typing.Any", "typing_extensions.Any"]))

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
    ],
    suppress = suppress(["PYI032"]),
)
