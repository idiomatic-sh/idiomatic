load("python/ruff/noqa-directives.star", "suppress")

NUM_QNS = ["builtins.int", "builtins.float", "builtins.complex"]
UNION_QNS = ["typing.Union", "typing_extensions.Union"]
SD_QNS = ["functools.singledispatch", "functools.singledispatchmethod"]
FN_KINDS = ["function-def", "async-function-def"]

def num_leaf():
    return contains(["name", "attribute"], outside = ["call", "list", "set", "dict"], qualified_name = NUM_QNS).no(
        ancestor("subscript").has(field("value", ["name", "attribute"], qualified_name = not_(UNION_QNS)).first()),
    )

def arm0():
    ann = field("annotation", "bin-op", op = "|")
    t = num_leaf()
    return select.ast("arg").has(
        ann.has(t),
        ancestor(FN_KINDS),
    ).has(distinct_count(series_value(t.qualified_name)).is_(gt(1))).emit(ann)

def arm1():
    ann = field("annotation", "subscript")
    t = num_leaf()
    return select.ast("arg").has(
        ann.has(field("value", ["name", "attribute"], qualified_name = UNION_QNS).first(), t),
        ancestor(FN_KINDS),
    ).has(distinct_count(series_value(t.qualified_name)).is_(gt(1))).emit(ann)

def arm6():
    ann = field("annotation")
    return select.ast(FN_KINDS).has(
        field("decorator-list", "decorator").has(child("attribute").has(field("value", "name").has(declaration(FN_KINDS, binding_writes = 0).has(field("decorator-list", "decorator").has(child(["name", "attribute"], qualified_name = SD_QNS)))).first(), field("attr", "identifier", text = "register"))),
        field("args", "arguments").has(child("parameter-with-default").has(child("arg").has(ann).first()).no(after("parameter-with-default")).first()).first(),
    ).emit(ann)

def arm7():
    ann = field("annotation")
    return select.ast(FN_KINDS).has(
        field("decorator-list", "decorator").has(child("attribute").has(field("value", "name").has(declaration(FN_KINDS, binding_writes = 0).has(field("decorator-list", "decorator").has(child(["name", "attribute"], qualified_name = SD_QNS)))).first(), field("attr", "identifier", text = "register"))),
        field("args", "arguments").has(
            child("parameter-with-default").has(child("arg").no(field("annotation")).first()).no(after("parameter-with-default")).first(),
            child("parameter-with-default").has(child("arg").has(ann).first()).count(after("parameter-with-default"), 1).first(),
        ).first(),
    ).emit(ann)

def arm8():
    mname = field("attr", "identifier")
    ann = field("annotation")
    return select.ast(FN_KINDS).has(
        field("decorator-list", "decorator").has(
            child("attribute").has(
                field("value", "attribute").has(
                    mname,
                    field("value", "name").has(
                        declaration("class-def").has(
                            field("body", FN_KINDS, binding_writes = 0).has(
                                field("name", "identifier", text = mname.text),
                                field("decorator-list", "decorator").has(child(["name", "attribute"], qualified_name = SD_QNS)),
                            ).first(),
                        ),
                    ).first(),
                ).first(),
                field("attr", "identifier", text = "register"),
            ),
        ),
        field("args", "arguments").has(child("parameter-with-default").has(child("arg").has(ann).first()).no(after("parameter-with-default")).first()).first(),
    ).emit(ann)

def arm9():
    mid = field("attr", "identifier")
    mname = field("attr", "identifier")
    ann = field("annotation")
    return select.ast(FN_KINDS).has(
        field("decorator-list", "decorator").has(
            child("attribute").has(
                field("value", "attribute").has(
                    mname,
                    field("value", "attribute").has(
                        mid,
                        field("value", "name").has(
                            declaration("class-def").has(
                                field("body", "class-def").has(
                                    field("name", "identifier", text = mid.text),
                                    field("body", FN_KINDS, binding_writes = 0).has(
                                        field("name", "identifier", text = mname.text),
                                        field("decorator-list", "decorator").has(child(["name", "attribute"], qualified_name = SD_QNS)),
                                    ).first(),
                                ).first(),
                            ),
                        ).first(),
                    ).first(),
                ).first(),
                field("attr", "identifier", text = "register"),
            ),
        ),
        field("args", "arguments").has(child("parameter-with-default").has(child("arg").has(ann).first()).no(after("parameter-with-default")).first()).first(),
    ).emit(ann)

QUERY = query(
    [arm0(), arm1()],
    unless = [arm6(), arm7(), arm8(), arm9()],
    suppress = suppress(["PYI041"]),
)
