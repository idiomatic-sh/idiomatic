load("python/ruff/noqa-directives.star", "suppress")

def arm0(branch):
    b = contains("constant", outside = "call")
    base = select.ast("call").has(field("func", ["name", "attribute"], qualified_name = "math.log"), b.has(parent("call-arguments")).no(before(), after("keyword")).count(after(), 1))
    if branch == 0:
        return base.has(b.numeric_float.is_(0), b.numeric_value.is_(2))
    elif branch == 1:
        return base.has(b.numeric_float.is_(0), b.numeric_value.is_(10))
    else:
        return base.has(b.numeric_float.is_(1), b.numeric_digits.matches(r"(?i)^0*(?:2(?:\.0*)?(?:e[+-]?0+)?|\.2e[+]?0*1|0\.2e[+]?0*1|10(?:\.0*)?(?:e[+-]?0+)?|1(?:\.0*)?e[+]?0*1|0?\.1e[+]?0*2|100(?:\.0*)?e-0*1)$"))

def arm1():
    b = contains(["name", "attribute"], outside = "call")
    return select.ast("call").has(field("func", ["name", "attribute"], qualified_name = "math.log"), b.has(parent("call-arguments")).no(before(), after("keyword")).count(after(), 1)).has(b.qualified_name.is_("math.e"))

QUERY = query(
    [arm0(branch) for branch in range(3)] + [arm1()],
    suppress = suppress(["FURB163"]),
)
