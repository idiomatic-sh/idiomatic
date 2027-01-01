load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    x = select.ast(["name", "attribute"])
    return x.has(x.qualified_name.is_(["typing.Dict", "typing.FrozenSet", "typing.List", "typing.Tuple", "typing.Type", "typing_extensions.Type", "typing.Deque", "typing_extensions.Deque", "typing.DefaultDict", "typing_extensions.DefaultDict"]))

def arm1():
    x = select.ast("attribute")
    return x.has(field("value", "name", qualified_name = "typing")).has(x.qualified_name.is_("typing.Set"))

def arm2():
    x = select.ast("name")
    return x.has(declaration("alias").has(parent("import-from").has(field("module", "identifier", text = "typing")))).has(x.qualified_name.is_("typing.Set"))

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
    ],
    suppress = suppress(["UP006"]),
)
