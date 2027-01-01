load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    a = field("left", "constant")
    b = field("comparators", "constant")
    return select.ast("compare").has(a, b).has(b.field_index.is_(0)).emit(a)

def arm1():
    a = field("comparators", "constant")
    imm = before()
    b = before("constant")
    return select.ast("compare").has(a.has(imm.first(), b.first())).count(field("comparators"), gt(1)).has(b.start.is_(imm.start)).emit(a)

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress(["PLR0133"]),
)
