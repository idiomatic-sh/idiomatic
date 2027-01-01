load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    t = field("targets", "name")
    return select.glob("**", path_matches = r"\.pyi$").ast("assign").has(t, field("value", "subscript").first()).emit(t)

def arm1():
    t = field("targets", "name")
    v = field("value", ["name", "attribute"])
    return select.glob("**", path_matches = r"\.pyi$").ast("assign").has(t, v.first()).has(v.qualified_name.is_(["typing.Any", "typing_extensions.Any"])).emit(t)

def arm2():
    t = field("targets", "name")
    return select.glob("**", path_matches = r"\.pyi$").ast("assign").has(t, field("value", "constant", text = "None").first()).emit(t)

def arm3():
    t = field("targets", "name")
    b = field("value", "bin-op")
    return select.glob("**", path_matches = r"\.pyi$").ast("assign").has(t, b.first()).has(b.op.is_("|")).emit(t)

def arm4():
    t = field("targets", "name")
    return select.ast("class-def").has(contains(["name", "attribute"], qualified_name = ["enum.Enum", "enum.IntEnum", "enum.StrEnum", "enum.Flag", "enum.IntFlag", "enum.ReprEnum"]).has(parent("call-arguments")), field("body", "assign").has(t)).emit(t)

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
        arm3(),
    ],
    unless = arm4(),
    suppress = suppress(["PYI026"]),
)
