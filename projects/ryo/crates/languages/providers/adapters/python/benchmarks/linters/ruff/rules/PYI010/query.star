load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    s = field("body", not_(["pass", "expr"]))
    return select.glob("**", path_matches = r"\.pyi$").ast(["function-def", "async-function-def"]).has(s).count(field("body"), 1).emit(s)

def arm1():
    s = field("body", "expr")
    return select.glob("**", path_matches = r"\.pyi$").ast(["function-def", "async-function-def"]).has(s.has(field("value", not_("constant")))).count(field("body"), 1).emit(s)

def arm2():
    s = field("body", "expr")
    v = field("value", "constant")
    return select.glob("**", path_matches = r"\.pyi$").ast(["function-def", "async-function-def"]).has(s.has(v.no(child("string-part")))).count(field("body"), 1).has(v.text.is_(not_("..."))).emit(s)

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
    ],
    suppress = suppress(["PYI010"]),
)
