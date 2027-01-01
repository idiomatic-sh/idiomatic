load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    b = select.ast(["name", "attribute"])
    s1 = field("body", "assign")
    v1 = field("value")
    s2 = field("body", "assign")
    v2 = field("value")
    return b.has(parent("call-arguments").has(parent("class-def").has(s1.has(v1), s2.has(v2)))).has(b.qualified_name.is_("enum.Enum"), s1.start.is_(lt(s2.start)), v1.expression_key.is_(v2.expression_key)).emit(s2)

def arm1():
    f = field("func", ["name", "attribute"])
    return select.ast("assign").has(field("value", "call").has(f)).has(f.qualified_name.is_("enum.auto"))

def arm2():
    f = field("func", ["name", "attribute"])
    return select.ast("assign").has(field("value", "tuple").has(field("elts", "call").has(f))).has(f.qualified_name.is_("enum.auto"))

def arm3():
    c = field("value", "constant")
    return select.glob("**", path_matches = r"\.pyi$").ast("assign").has(c).has(c.text.is_("..."))

def arm4():
    f = field("func", ["name", "attribute"])
    s = parent("assign")
    return select.glob("**", path_matches = r"\.pyi$").ast("constant", text = "...").has(parent("call-arguments").has(parent("call").has(f, s))).no(after("keyword"), before()).count(after(), 1).has(f.qualified_name.is_(["typing.cast", "typing_extensions.cast"])).emit(s)

QUERY = query(
    arm0(),
    unless = [
        arm1(),
        arm2(),
        arm3(),
        arm4(),
    ],
    suppress = suppress(["PIE796"]),
)
