load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    one = field("operand", "constant")
    c = parent("call")
    f = field("func", ["name", "attribute"])
    return select.ast("subscript").has(field("slice", "slice").has(field("step", "unary-op", tag = "minus").has(one)).no(field("lower"), field("upper")), parent("call-arguments").has(c.has(f))).no(after()).has(f.qualified_name.is_(["builtins.reversed", "builtins.set", "builtins.sorted"]), one.numeric_float.is_(0), one.numeric_value.is_(1)).emit(c)

QUERY = query(
    arm0(),
    suppress = suppress(["C415"]),
)
