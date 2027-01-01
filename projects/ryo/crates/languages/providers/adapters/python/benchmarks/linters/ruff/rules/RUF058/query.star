load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    sc = parent("call")
    return select.ast("call").has(
        field("func", ["name", "attribute"], qualified_name = "builtins.zip").first(),
        parent("call-arguments").has(
            sc.has(field("func", ["name", "attribute"], qualified_name = "itertools.starmap").first()),
        ),
    ).no(before(), after("keyword")).count(after(), 1).emit(sc)

def arm1():
    sc = select.ast("call")
    return sc.has(
        field("func", ["name", "attribute"], qualified_name = "itertools.starmap").first(),
        child("call-arguments").has(
            child("call").has(
                field("func", ["name", "attribute"], qualified_name = "builtins.zip").first(),
                child("call-arguments").has(child("keyword")),
            ),
        ),
    )

def arm2():
    sc = select.ast("call")
    return sc.has(
        field("func", ["name", "attribute"], qualified_name = "itertools.starmap").first(),
        child("call-arguments").has(
            child("call").has(
                field("func", ["name", "attribute"], qualified_name = "builtins.zip").first(),
                child("call-arguments").has(child("starred").no(after(not_("starred")), before(not_("starred")))),
            ),
        ),
    )

QUERY = query(
    arm0(),
    unless = [
        arm1(),
        arm2(),
    ],
    suppress = suppress(["RUF058"]),
)
