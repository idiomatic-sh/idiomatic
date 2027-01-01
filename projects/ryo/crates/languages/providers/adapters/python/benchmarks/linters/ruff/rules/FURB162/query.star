load("python/ruff/noqa-directives.star", "suppress")

UTC_OFFSETS = ["+00:00", "+0000", "+00", "-00:00", "-0000", "-00"]
FROMISO_QN = "datetime.datetime.fromisoformat"

def arm0():
    r = child("call")
    a0 = child("constant", string_decoded = "Z")
    a1 = child("constant", string_decoded = UTC_OFFSETS)
    return select.ast("call").has(
        field("func", ["name", "attribute"], qualified_name = FROMISO_QN),
        child("call-arguments").has(
            r.has(
                field("func", "attribute", static_name = "replace"),
                child("call-arguments").has(a0.first(), a1.last()).count(child(), 2),
            ).no(after(), before()),
        ),
    ).emit(r)

def arm1():
    b = child("bin-op", tag = "plus")
    c_strip = field("left", "call")
    off = field("right", "constant", string_decoded = UTC_OFFSETS)
    return select.ast("call").has(
        field("func", ["name", "attribute"], qualified_name = FROMISO_QN),
        child("call-arguments").has(
            b.has(
                c_strip.has(
                    field("func", "attribute", static_name = ["strip", "rstrip"]),
                    child("call-arguments").has(child("constant", string_decoded = "Z").no(after(), before())),
                ),
                off,
            ).no(after(), before()),
        ),
    ).emit(b)

def arm2():
    f = field("func", ["name", "attribute"])
    c = field("operand", "constant")
    off = field("right", "constant")
    return select.ast("bin-op", tag = "plus").has(
        parent("call-arguments").has(parent("call").has(f)),
        field("left", "subscript").has(field("slice", "slice").has(field("upper", "unary-op", tag = "minus").has(c)).no(field("lower"), field("step"))),
        off,
    ).no(after(), before()).has(f.qualified_name.is_(FROMISO_QN), c.numeric_value.is_(1), off.string_decoded.is_(UTC_OFFSETS))

QUERY = query(
    [arm0(), arm1(), arm2()],
    suppress = suppress(["FURB162"]),
)
