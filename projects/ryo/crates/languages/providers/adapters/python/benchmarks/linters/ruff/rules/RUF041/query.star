load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    rv = field("value", ["name", "attribute"])
    iv = field("value", ["name", "attribute"])
    return select.ast("subscript").has(rv.first(), field("slice", "subscript").has(iv.first(), field("slice", not_(["subscript", "tuple"])))).has(rv.qualified_name.is_(["typing.Literal", "typing_extensions.Literal"]), iv.qualified_name.is_(["typing.Literal", "typing_extensions.Literal"]))

def arm1():
    rv = field("value", ["name", "attribute"])
    iv = field("value", ["name", "attribute"])
    return select.ast("subscript").has(rv.first(), field("slice", "subscript").has(iv.first(), field("slice", "tuple").has(field("elts", not_("subscript"))))).has(rv.qualified_name.is_(["typing.Literal", "typing_extensions.Literal"]), iv.qualified_name.is_(["typing.Literal", "typing_extensions.Literal"]))

def arm2():
    rv = field("value", ["name", "attribute"])
    iv = field("value", ["name", "attribute"])
    return select.ast("subscript").has(rv.first(), field("slice", "tuple").has(field("elts", "subscript").has(iv.first(), field("slice", not_(["subscript", "tuple"]))))).has(rv.qualified_name.is_(["typing.Literal", "typing_extensions.Literal"]), iv.qualified_name.is_(["typing.Literal", "typing_extensions.Literal"]))

def arm3():
    rv = field("value", ["name", "attribute"])
    iv = field("value", ["name", "attribute"])
    return select.ast("subscript").has(rv.first(), field("slice", "tuple").has(field("elts", "subscript").has(iv.first(), field("slice", "tuple").has(field("elts", not_("subscript")))))).has(rv.qualified_name.is_(["typing.Literal", "typing_extensions.Literal"]), iv.qualified_name.is_(["typing.Literal", "typing_extensions.Literal"]))

def arm4():
    rv = field("value", ["name", "attribute"])
    mv = field("value", ["name", "attribute"])
    iv = field("value", ["name", "attribute"])
    return select.ast("subscript").has(rv.first(), field("slice", "subscript").has(mv.first(), contains("subscript").has(iv.first(), field("slice", not_(["subscript", "tuple"]))))).has(rv.qualified_name.is_(["typing.Literal", "typing_extensions.Literal"]), mv.qualified_name.is_(["typing.Literal", "typing_extensions.Literal"]), iv.qualified_name.is_(["typing.Literal", "typing_extensions.Literal"]))

def arm5():
    rv = field("value", ["name", "attribute"])
    mv = field("value", ["name", "attribute"])
    iv = field("value", ["name", "attribute"])
    return select.ast("subscript").has(rv.first(), field("slice", "tuple").has(field("elts", "subscript").has(mv.first(), contains("subscript").has(iv.first(), field("slice", not_(["subscript", "tuple"])))))).has(rv.qualified_name.is_(["typing.Literal", "typing_extensions.Literal"]), mv.qualified_name.is_(["typing.Literal", "typing_extensions.Literal"]), iv.qualified_name.is_(["typing.Literal", "typing_extensions.Literal"]))

def arm6():
    ov = field("value", ["name", "attribute"])
    root = field("slice", "subscript")
    return select.ast("subscript").has(ov.first(), root).has(ov.qualified_name.is_(["typing.Literal", "typing_extensions.Literal"])).emit(root)

def arm7():
    ov = field("value", ["name", "attribute"])
    root = field("elts", "subscript")
    return select.ast("subscript").has(ov.first(), field("slice", "tuple").has(root)).has(ov.qualified_name.is_(["typing.Literal", "typing_extensions.Literal"])).emit(root)

def arm8():
    f = field("func", ["name", "attribute"])
    root = field("value", "subscript")
    return select.ast("call").has(f, child("call-arguments").has(child("keyword").has(root.first()))).has(f.qualified_name.is_("builtins.bool")).emit(root)

def arm9():
    f = field("func", ["name", "attribute"])
    root = contains("subscript")
    return select.ast("call").has(f, child("call-arguments").has(child("keyword").has(field("value").has(root).first()))).has(f.qualified_name.is_("builtins.bool")).emit(root)

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
        arm3(),
        arm4(),
        arm5(),
    ],
    unless = [
        arm6(),
        arm7(),
        arm8(),
        arm9(),
    ],
    suppress = suppress(["RUF041"]),
)
