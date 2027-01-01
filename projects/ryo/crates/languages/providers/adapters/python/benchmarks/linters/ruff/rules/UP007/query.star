load("python/ruff/noqa-directives.star", "suppress")

UNION_QNS = ["typing.Union", "typing_extensions.Union"]
NOT_PYI = not_(r"\.pyi$")

def union_val():
    return field("value", ["name", "attribute"], qualified_name = UNION_QNS).first()

def future_ann():
    return field("body", "import-from").has(
        field("module", "identifier", text = "__future__"),
        field("names", "alias").has(field("name", "identifier", text = "annotations")),
    )

def arm0_no_str():
    return select.ast("subscript").has(union_val()).no(
        field("slice", "constant").has(child("string-part")),
        field("slice", "tuple").has(field("elts", "constant").has(child("string-part"))),
        field("slice", "tuple").has(field("elts", "tuple").has(field("elts", "constant").has(child("string-part")))),
    )

def arm0_pyi():
    return select.glob("**", path_suffixes = ".pyi").ast("subscript").has(union_val())

def arm0_future():
    fi = future_ann().first()
    u = select.glob("**", path_matches = NOT_PYI).ast(["name", "attribute"], qualified_name = UNION_QNS)
    s = parent("subscript")
    return u.has(
        s.has(
            field("value", ["name", "attribute"], start = u.start).first(),
            ancestor("module").has(fi),
        ),
    ).has(fi.start.is_(lt(s.start))).emit(s)

def arm0_in_const():
    return select.glob("**", path_matches = NOT_PYI).ast("subscript").has(union_val(), ancestor("constant"))

def arm0_in_fn_ann():
    return select.glob("**", path_matches = NOT_PYI).ast("subscript").has(
        union_val(),
        ancestor("ann-assign").has(ancestor(["function-def", "async-function-def"])),
    )

def arm0_in_tc():
    u = select.glob("**", path_matches = NOT_PYI).ast(["name", "attribute"], qualified_name = UNION_QNS)
    s = parent("subscript")
    return u.has(
        s.has(
            field("value", ["name", "attribute"], start = u.start).first(),
            ancestor("if").has(field("test", ["name", "attribute"], text = "TYPE_CHECKING")),
        ),
    ).emit(s)

def arm0_in_tc_attr():
    u = select.glob("**", path_matches = NOT_PYI).ast(["name", "attribute"], qualified_name = UNION_QNS)
    s = parent("subscript")
    return u.has(
        s.has(
            field("value", ["name", "attribute"], start = u.start).first(),
            ancestor("if").has(field("test", "attribute", ends_with = ".TYPE_CHECKING")),
        ),
    ).emit(s)

def arm1():
    return select.ast("subscript").has(union_val(), field("slice", "starred"))

def arm2():
    return select.ast("subscript").has(union_val(), field("slice", "tuple").has(contains("starred")))

def arm3():
    return select.ast("subscript").has(union_val(), field("slice", ["name", "attribute"], qualified_name = ["typing.NamedTuple", "typing_extensions.NamedTuple"]))

def arm4():
    return select.ast("subscript").has(union_val(), field("slice", "tuple").has(field("elts", ["name", "attribute"], qualified_name = ["typing.NamedTuple", "typing_extensions.NamedTuple"])))

def arm11():
    u = select.glob("**", path_matches = NOT_PYI).ast(["name", "attribute"], qualified_name = UNION_QNS)
    s = parent("subscript")
    return u.has(
        s.has(
            field("value", ["name", "attribute"], start = u.start).first(),
            field("slice", "constant").has(child("string-part")),
            ancestor("elif-else-clause").has(parent("if").has(field("test", ["name", "attribute"], static_name = "TYPE_CHECKING"))),
        ),
    ).emit(s)

def arm12():
    u = select.glob("**", path_matches = NOT_PYI).ast(["name", "attribute"], qualified_name = UNION_QNS)
    s = parent("subscript")
    return u.has(
        s.has(
            field("value", ["name", "attribute"], start = u.start).first(),
            field("slice", "tuple").has(field("elts", "constant").has(child("string-part"))),
            ancestor("elif-else-clause").has(parent("if").has(field("test", ["name", "attribute"], static_name = "TYPE_CHECKING"))),
        ),
    ).emit(s)

QUERY = query(
    [arm0_no_str(), arm0_pyi(), arm0_future(), arm0_in_const(), arm0_in_fn_ann(), arm0_in_tc(), arm0_in_tc_attr()],
    unless = [arm1(), arm2(), arm3(), arm4(), arm11(), arm12()],
    suppress = suppress(["UP007"]),
)
