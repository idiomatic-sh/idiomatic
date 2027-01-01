load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    x = field("left", ["name", "attribute"])
    return select.ast("compare").has(x).has(x.qualified_name.is_(["math.nan", "numpy.nan", "numpy.NAN", "numpy.NaN"])).emit(x)

def arm1():
    x = field("comparators", ["name", "attribute"])
    return select.ast("compare").has(x).has(x.qualified_name.is_(["math.nan", "numpy.nan", "numpy.NAN", "numpy.NaN"])).emit(x)

def arm2():
    x = field("value", ["name", "attribute"])
    return select.ast("match-case").has(field("pattern", "match-value").has(x)).has(x.qualified_name.is_(["math.nan", "numpy.nan", "numpy.NAN", "numpy.NaN"])).emit(x)

def arm3():
    f = field("func", ["name", "attribute"])
    s = child("constant")
    return select.ast("call").has(f, parent("compare"), child("call-arguments").has(s.has(child("string-part"))).count(child(), 1)).has(f.qualified_name.is_("builtins.float"), s.string_decoded.matches(r"(?i)^\s*[+-]?nan\s*$"))

def arm4():
    f = field("func", ["name", "attribute"])
    s = child("constant")
    return select.ast("call").has(f, parent("match-value").has(parent("match-case")), child("call-arguments").has(s.has(child("string-part"))).count(child(), 1)).has(f.qualified_name.is_("builtins.float"), s.string_decoded.matches(r"(?i)^\s*[+-]?nan\s*$"))

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
        arm3(),
        arm4(),
    ],
    suppress = suppress(["PLW0177"]),
)
