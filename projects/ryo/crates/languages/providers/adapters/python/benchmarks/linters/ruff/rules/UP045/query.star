load("python/ruff/noqa-directives.star", "suppress")

OPT_QNS = ["typing.Optional", "typing_extensions.Optional"]
NOT_PYI = not_(r"\.pyi$")

def opt_sub(glob_kwargs = None):
    root = select.ast(["name", "attribute"], qualified_name = OPT_QNS) if glob_kwargs == None else select.glob("**", **glob_kwargs).ast(["name", "attribute"], qualified_name = OPT_QNS)
    s = parent("subscript")
    return root, s, field("value", ["name", "attribute"], start = root.start).first()

def future_ann():
    return field("body", "import-from").has(
        field("module", "identifier", text = "__future__"),
        field("names", "alias").has(field("name", "identifier", text = "annotations")),
    ).first()

def arm0_no_str():
    r, s, v = opt_sub()
    return r.has(s.has(v).no(
        field("slice", "constant").has(child("string-part")),
        field("slice", "tuple").has(field("elts", "constant").has(child("string-part"))),
    )).emit(s)

def arm0_pyi():
    r, s, v = opt_sub({"path_suffixes": ".pyi"})
    return r.has(s.has(v)).emit(s)

def arm0_future():
    r, s, v = opt_sub({"path_matches": NOT_PYI})
    return r.has(s.has(v, ancestor("module").has(future_ann()))).emit(s)

def arm0_in_tc():
    r, s, v = opt_sub({"path_matches": NOT_PYI})
    return r.has(s.has(v, ancestor("if").has(field("test", ["name", "attribute"], text = "TYPE_CHECKING")))).emit(s)

def arm0_in_tc_attr():
    r, s, v = opt_sub({"path_matches": NOT_PYI})
    return r.has(s.has(v, ancestor("if").has(field("test", "attribute", ends_with = ".TYPE_CHECKING")))).emit(s)

def arm1():
    r, s, v = opt_sub()
    return r.has(s.has(v, field("slice", "starred"))).emit(s)

def arm2():
    r, s, v = opt_sub()
    return r.has(s.has(v, field("slice", "tuple").has(contains("starred")))).emit(s)

def arm3():
    r, s, v = opt_sub()
    return r.has(s.has(v, field("slice", ["name", "attribute"], qualified_name = ["typing.NamedTuple", "typing_extensions.NamedTuple"]))).emit(s)

def arm6():
    r, s, v = opt_sub({"path_matches": NOT_PYI})
    return r.has(
        s.has(
            v,
            field("slice", "constant").has(child("string-part")),
            ancestor("elif-else-clause").has(parent("if").has(field("test", ["name", "attribute"], static_name = "TYPE_CHECKING"))),
        ),
    ).emit(s)

def arm7():
    r, s, v = opt_sub({"path_matches": NOT_PYI})
    return r.has(
        s.has(
            v,
            field("slice", "tuple").has(field("elts", "constant").has(child("string-part"))),
            ancestor("elif-else-clause").has(parent("if").has(field("test", ["name", "attribute"], static_name = "TYPE_CHECKING"))),
        ),
    ).emit(s)

QUERY = query(
    [arm0_no_str(), arm0_pyi(), arm0_future(), arm0_in_tc(), arm0_in_tc_attr()],
    unless = [arm1(), arm2(), arm3(), arm6(), arm7()],
    suppress = suppress(["UP045"]),
)
