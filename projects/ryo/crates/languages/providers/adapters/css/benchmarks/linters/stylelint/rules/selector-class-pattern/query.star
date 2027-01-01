load("css/stylelint/stylelint-directives.star", "suppress")

def arm0():
    cls = child("ident-token")
    return select.ast("prelude").has(parent("qualified-rule"), cls.has(prev("delim-token", text = "."))).has(cls.static_name.matches(not_(r"^([a-z][a-z0-9]*)(-[a-z0-9]+)*$"))).emit(cls)

def arm1():
    cls = child("ident-token")
    return select.ast("function").has(ancestor("prelude").has(parent("qualified-rule")), cls.has(prev("delim-token", text = "."))).has(cls.static_name.matches(not_(r"^([a-z][a-z0-9]*)(-[a-z0-9]+)*$"))).emit(cls)

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress(["selector-class-pattern"]),
)
