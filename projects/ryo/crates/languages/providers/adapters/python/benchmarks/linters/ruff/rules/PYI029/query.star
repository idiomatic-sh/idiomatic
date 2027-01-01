load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    n = field("name", "identifier")
    r = field("returns", ["name", "attribute"])
    return select.glob("**", path_matches = r"\.pyi$").ast(["function-def", "async-function-def"]).has(n, r, field("args", "arguments").no(field("kwonlyargs"), field("kwonlyargs")), ancestor("class-def")).has(n.text.is_(["__str__", "__repr__"]), r.qualified_name.is_("builtins.str")).emit(n)

def arm1():
    n = field("name", "identifier")
    return select.glob("**", path_matches = r"\.pyi$").ast(["function-def", "async-function-def"]).has(n, field("args", "arguments").count(field("args"), gt(1))).has(n.text.is_(["__str__", "__repr__"])).emit(n)

def arm2():
    n = field("name", "identifier")
    return select.glob("**", path_matches = r"\.pyi$").ast(["function-def", "async-function-def"]).has(n, field("args", "arguments").count(field("posonlyargs"), gt(1))).has(n.text.is_(["__str__", "__repr__"])).emit(n)

def arm3():
    n = field("name", "identifier")
    return select.glob("**", path_matches = r"\.pyi$").ast(["function-def", "async-function-def"]).has(n, field("args", "arguments").has(field("posonlyargs"), field("args"))).has(n.text.is_(["__str__", "__repr__"])).emit(n)

def arm4():
    n = field("name", "identifier")
    return select.glob("**", path_matches = r"\.pyi$").ast("parameter-with-default").has(after("parameter-with-default").first(), parent("arguments").has(parent(["function-def", "async-function-def"]).has(n))).has(n.text.is_(["__str__", "__repr__"])).emit(n)

def arm5():
    n = field("name", "identifier")
    return select.glob("**", path_matches = r"\.pyi$").ast("parameter-with-default").has(after("arg").first(), parent("arguments").has(parent(["function-def", "async-function-def"]).has(n))).has(n.text.is_(["__str__", "__repr__"])).emit(n)

def arm6():
    d = select.glob("**", path_matches = r"\.pyi$").ast(["name", "attribute"])
    n = field("name", "identifier")
    return d.has(parent("decorator").has(parent(["function-def", "async-function-def"]).has(n))).has(n.text.is_(["__str__", "__repr__"]), d.qualified_name.is_(["abc.abstractmethod", "typing.abstractmethod", "typing_extensions.abstractmethod"])).emit(n)

QUERY = query(
    arm0(),
    unless = [
        arm1(),
        arm2(),
        arm3(),
        arm4(),
        arm5(),
        arm6(),
    ],
    suppress = suppress(["PYI029"]),
)
