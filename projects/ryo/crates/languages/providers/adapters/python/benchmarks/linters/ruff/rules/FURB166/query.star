load("python/ruff/noqa-directives.star", "suppress")

BASES = [2, 8, 16]

def slice_2():
    lo = field("lower", "constant")
    return lo, child("subscript").has(field("slice", "slice").has(lo).no(field("upper"), field("step")))

def arm0(base_val):
    lo, sub = slice_2()
    b = child("constant")
    return select.ast("call").has(
        field("func", ["name", "attribute"], qualified_name = "builtins.int"),
        child("call-arguments").has(sub.first(), b.last()).count(child(), 2),
    ).has(lo.numeric_float.is_(0), lo.numeric_value.is_(2), b.numeric_float.is_(0), b.numeric_value.is_(base_val))

def arm1(base_val):
    lo, sub = slice_2()
    b = field("value", "constant")
    return select.ast("call").has(
        field("func", ["name", "attribute"], qualified_name = "builtins.int"),
        child("call-arguments").has(sub.first(), child("keyword").has(field("arg", "identifier", text = "base"), b).last()).count(child(), 2),
    ).has(lo.numeric_float.is_(0), lo.numeric_value.is_(2), b.numeric_float.is_(0), b.numeric_value.is_(base_val))

QUERY = query(
    [arm0(v) for v in BASES] + [arm1(v) for v in BASES],
    suppress = suppress(["FURB166"]),
)
