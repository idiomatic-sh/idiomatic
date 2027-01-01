load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    v = field("value", not_(["constant", "call", "name", "attribute", "subscript", "bin-op"]))
    return select.glob("**", path_matches = r"\.pyi$").ast("assign").has(field("targets", "name"), v.first()).no(ancestor(["function-def", "async-function-def"])).count(field("targets"), 1).emit(v)

def arm0_binop_other():
    v = field("value", "bin-op", tag = ["plus", "minus", "star", "slash", "doubleslash", "percent", "doublestar", "at", "leftshift", "rightshift", "amper", "circumflex"])
    return select.glob("**", path_matches = r"\.pyi$").ast("assign").has(field("targets", "name"), v.first()).no(ancestor(["function-def", "async-function-def"])).count(field("targets"), 1).emit(v)

def arm0_vbar_bad(inner):
    v = field("value", "bin-op", tag = "vbar")
    return select.glob("**", path_matches = r"\.pyi$").ast("assign").has(field("targets", "name"), v.has(inner).first()).no(ancestor(["function-def", "async-function-def"])).count(field("targets"), 1).emit(v)

def arm1():
    v = field("value", not_("constant"))
    return select.glob("**", path_matches = r"\.pyi$").ast("ann-assign").has(v.first()).no(ancestor(["function-def", "async-function-def"])).emit(v)

def arm2():
    t = field("targets", "name")
    v = field("value")
    return select.ast("assign").has(t, v.first()).no(ancestor("class-def")).has(t.static_name.is_("__all__")).emit(v)

def arm3():
    t = field("target", "name")
    v = field("value")
    return select.ast("ann-assign").has(t, v.first()).no(ancestor("class-def")).has(t.static_name.is_("__all__")).emit(v)

def arm4():
    t = field("targets", "name")
    v = field("value")
    return select.ast("class-def").has(field("body", "assign").has(t, v.first())).has(t.static_name.is_(["__slots__", "__match_args__"])).emit(v)

def arm5():
    t = field("target", "name")
    v = field("value")
    return select.ast("class-def").has(field("body", "ann-assign").has(t, v.first())).has(t.static_name.is_(["__slots__", "__match_args__"])).emit(v)

def arm6():
    ann = field("annotation", ["name", "attribute"])
    v = field("value")
    return select.ast("ann-assign").has(ann, v.first()).has(ann.qualified_name.is_(["typing.TypeAlias", "typing_extensions.TypeAlias"])).emit(v)

def arm7():
    ann = field("annotation", ["name", "attribute"])
    v = field("value", ["name", "attribute"])
    return select.ast("ann-assign").has(ann, v.first()).has(ann.qualified_name.is_(["typing.Final", "typing_extensions.Final"])).emit(v)

def arm8():
    v = field("value", "call")
    f = field("func", ["name", "attribute"])
    return select.ast("assign").has(v.has(f).first()).has(f.qualified_name.is_(["typing.TypeVar", "typing.ParamSpec", "typing.TypeVarTuple", "typing.NewType", "typing_extensions.TypeVar", "typing_extensions.ParamSpec", "typing_extensions.TypeVarTuple", "typing_extensions.NewType"])).emit(v)

def arm9():
    v = field("value", "call")
    f = field("func", ["name", "attribute"])
    return select.ast("ann-assign").has(v.has(f).first()).has(f.qualified_name.is_(["typing.TypeVar", "typing.ParamSpec", "typing.TypeVarTuple", "typing.NewType", "typing_extensions.TypeVar", "typing_extensions.ParamSpec", "typing_extensions.TypeVarTuple", "typing_extensions.NewType"])).emit(v)

def arm10():
    c = field("operand", "constant")
    return select.ast("unary-op", tag = "minus").has(c).has(c.numeric_digits.matches(r"."))

def arm11():
    a = field("operand", "attribute")
    return select.ast("unary-op", tag = "minus").has(a).has(a.qualified_name.is_(["math.inf", "math.e", "math.pi", "math.tau"]))

def arm12():
    l = field("left", "constant")
    return select.ast("bin-op", op = ["+", "-"]).has(l, field("right", "constant", ends_with = "j")).has(l.numeric_digits.matches(r"."), (l.end - l.start).is_(le(10)))

def arm13():
    l = field("left", "constant")
    return select.ast("bin-op", op = ["+", "-"]).has(l, field("right", "constant", ends_with = "J")).has(l.numeric_digits.matches(r"."), (l.end - l.start).is_(le(10)))

def arm14():
    l = field("operand", "constant")
    return select.ast("bin-op", op = ["+", "-"]).has(field("left", "unary-op", tag = "minus").has(l), field("right", "constant", ends_with = "j")).has(l.numeric_digits.matches(r"."), (l.end - l.start).is_(le(10)))

def arm15():
    l = field("operand", "constant")
    return select.ast("bin-op", op = ["+", "-"]).has(field("left", "unary-op", tag = "minus").has(l), field("right", "constant", ends_with = "J")).has(l.numeric_digits.matches(r"."), (l.end - l.start).is_(le(10)))

def arm16():
    v = select.ast("attribute")
    return v.has(v.qualified_name.is_(["math.inf", "math.nan", "math.e", "math.pi", "math.tau", "sys.stdin", "sys.stdout", "sys.stderr", "sys.version", "sys.version_info", "sys.platform", "sys.executable", "sys.prefix", "sys.exec_prefix", "sys.base_prefix", "sys.byteorder", "sys.maxsize", "sys.hexversion", "sys.winver"]))

def arm18():
    a = field("elts", "attribute")
    return select.ast(["list", "tuple", "set"]).has(a).no(field("elts", not_(["constant", "attribute", "unary-op"])), field("elts").count(after(), 10)).has(a.qualified_name.is_(["math.inf", "math.nan", "math.e", "math.pi", "math.tau", "sys.stdin", "sys.stdout", "sys.stderr", "sys.version", "sys.version_info", "sys.platform", "sys.executable", "sys.prefix", "sys.exec_prefix", "sys.base_prefix", "sys.byteorder", "sys.maxsize", "sys.hexversion", "sys.winver"]))

def arm19():
    a = field("values", "attribute")
    return select.ast("dict").has(a).no(field("keys", not_(["constant", "attribute", "unary-op"])), field("values", not_(["constant", "attribute", "unary-op"])), field("values").count(after(), 20)).has(a.qualified_name.is_(["math.inf", "math.nan", "math.e", "math.pi", "math.tau", "sys.stdin", "sys.stdout", "sys.stderr", "sys.version", "sys.version_info", "sys.platform", "sys.executable", "sys.prefix", "sys.exec_prefix", "sys.base_prefix", "sys.byteorder", "sys.maxsize", "sys.hexversion", "sys.winver"]))

QUERY = query(
    [
        arm0(),
        arm0_binop_other(),
        arm0_vbar_bad(contains(not_(["bin-op", "name", "attribute", "subscript", "constant"]))),
        arm0_vbar_bad(contains("constant", text = not_("None"))),
        arm0_vbar_bad(contains("bin-op", tag = ["plus", "minus", "star", "slash", "doubleslash", "percent", "doublestar", "at", "leftshift", "rightshift", "amper", "circumflex"])),
        arm1(),
    ],
    unless = [
        arm2(),
        arm3(),
        arm4(),
        arm5(),
        arm6(),
        arm7(),
        arm8(),
        arm9(),
        arm10(),
        arm11(),
        arm12(),
        arm13(),
        arm14(),
        arm15(),
        arm16(),
        select.ast(["list", "tuple", "set"]).no(field("elts", not_("constant")), field("elts").count(after(), 10)),
        arm18(),
        select.ast("dict").no(field("keys", not_("constant")), field("values", not_("constant")), field("values").count(after(), 20)),
        arm19(),
    ],
    suppress = suppress(["PYI015"]),
)
