load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    n = field("target", "name")
    return select.glob("**", path_matches = r"\.pyi$").ast("ann-assign").has(n).no(field("value"), ancestor(["class-def", "function-def", "async-function-def", "lambda"])).has(n.static_name.is_("__all__"))

def arm1():
    n = field("target", "name")
    return select.glob("**", path_matches = r"\.pyi$").ast("ann-assign").has(n, nearest(["class-def", "function-def", "async-function-def", "lambda"]).has(child("name-token", text = "class"))).no(field("value")).has(n.static_name.is_(["__slots__", "__match_args__"]))

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress(["PYI035"]),
)
