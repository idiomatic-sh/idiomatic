load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    x = select.ast("attribute")
    return x.has(field("attr", "identifier", text = ["A", "I", "L", "M", "S", "T", "U", "X"])).has(x.qualified_name.is_(["re.A", "re.I", "re.L", "re.M", "re.S", "re.T", "re.U", "re.X"]))

def arm1():
    x = select.ast("name")
    return x.has(declaration("alias").has(field("name", "identifier", text = ["A", "I", "L", "M", "S", "T", "U", "X"]))).has(x.qualified_name.is_(["re.A", "re.I", "re.L", "re.M", "re.S", "re.T", "re.U", "re.X"]))

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress(["FURB167"]),
)
