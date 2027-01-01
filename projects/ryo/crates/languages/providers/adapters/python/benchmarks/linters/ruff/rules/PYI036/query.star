load("python/ruff/noqa-directives.star", "suppress")

UNUSED_TYPES = ["builtins.object", "_typeshed.Unused"]
OPT_TYPES = ["typing.Optional", "typing_extensions.Optional"]
UNION_TYPES = ["typing.Union", "typing_extensions.Union"]
TYPE_CTORS = ["builtins.type", "typing.Type", "typing_extensions.Type"]
OVERLOAD_DECS = ["typing.overload", "typing_extensions.overload"]

def arm0():
    a = field("args", "arguments")
    return select.ast("class-def").has(field("body", "function-def", static_name = "__exit__").has(a.no(field("vararg"), contains("arg").has(parent("parameter-with-default").no(after("star")).count(after("parameter-with-default"), 3))))).emit(a)

def arm1():
    a = field("args", "arguments")
    return select.ast("class-def").has(field("body", "async-function-def", static_name = "__aexit__").has(a.no(field("vararg"), contains("arg").has(parent("parameter-with-default").no(after("star")).count(after("parameter-with-default"), 3))))).emit(a)

def arm2():
    ann = field("annotation")
    return select.ast("class-def").has(field("body", "function-def", static_name = "__exit__").has(field("args", "arguments").has(field("vararg", "arg").has(ann)).no(contains("arg").has(parent("parameter-with-default").no(after("star")).count(after("parameter-with-default"), 3))))).emit(ann)

def arm3():
    ann = field("annotation")
    return select.ast("class-def").has(field("body", "async-function-def", static_name = "__aexit__").has(field("args", "arguments").has(field("vararg", "arg").has(ann)).no(contains("arg").has(parent("parameter-with-default").no(after("star")).count(after("parameter-with-default"), 3))))).emit(ann)

def arm4():
    st = child("star")
    p = child("arg")
    return select.ast("class-def").has(field("body", "function-def", static_name = "__exit__").has(field("args", "arguments").has(st.first(), child("parameter-with-default", start = gt(st.start)).has(p.no(before()))))).emit(p)

def arm5():
    st = child("star")
    p = child("arg")
    return select.ast("class-def").has(field("body", "async-function-def", static_name = "__aexit__").has(field("args", "arguments").has(st.first(), child("parameter-with-default", start = gt(st.start)).has(p.no(before()))))).emit(p)

def arm6():
    p = contains("arg")
    return select.ast("class-def").has(field("body", "function-def", static_name = "__exit__").has(field("args", "arguments").has(p.has(parent("parameter-with-default").no(after("star")).count(after("parameter-with-default"), gt(3))).no(before())))).emit(p)

def arm7():
    p = contains("arg")
    return select.ast("class-def").has(field("body", "async-function-def", static_name = "__aexit__").has(field("args", "arguments").has(p.has(parent("parameter-with-default").no(after("star")).count(after("parameter-with-default"), gt(3))).no(before())))).emit(p)

def arm8():
    ann = field("annotation")
    return select.ast("class-def").has(field("body", "function-def", static_name = "__exit__").has(field("args", "arguments").has(contains("arg").has(ann, parent("parameter-with-default").no(after("star")).count(after("parameter-with-default"), 1))))).emit(ann)

def arm9():
    ann = field("annotation")
    return select.ast("class-def").has(field("body", "async-function-def", static_name = "__aexit__").has(field("args", "arguments").has(contains("arg").has(ann, parent("parameter-with-default").no(after("star")).count(after("parameter-with-default"), 1))))).emit(ann)

def arm10():
    ann = field("annotation")
    return select.ast("class-def").has(field("body", "function-def", static_name = "__exit__").has(field("args", "arguments").has(contains("arg").has(ann, parent("parameter-with-default").no(after("star")).count(after("parameter-with-default"), 2))))).emit(ann)

def arm11():
    ann = field("annotation")
    return select.ast("class-def").has(field("body", "async-function-def", static_name = "__aexit__").has(field("args", "arguments").has(contains("arg").has(ann, parent("parameter-with-default").no(after("star")).count(after("parameter-with-default"), 2))))).emit(ann)

def arm12():
    ann = field("annotation")
    return select.ast("class-def").has(field("body", "function-def", static_name = "__exit__").has(field("args", "arguments").has(contains("arg").has(ann, parent("parameter-with-default").no(after("star")).count(after("parameter-with-default"), 3))))).emit(ann)

def arm13():
    ann = field("annotation")
    return select.ast("class-def").has(field("body", "async-function-def", static_name = "__aexit__").has(field("args", "arguments").has(contains("arg").has(ann, parent("parameter-with-default").no(after("star")).count(after("parameter-with-default"), 3))))).emit(ann)

def arm14():
    ann = select.ast(["name", "attribute"])
    return ann.has(ann.qualified_name.is_(UNUSED_TYPES))

def param_at(pos, ann):
    return select.ast("parameter-with-default").no(after("star")).count(after("parameter-with-default"), pos).has(child("arg").has(ann).first()).emit(ann)

def arm15():
    ann = field("annotation", "subscript").has(field("value", ["name", "attribute"], qualified_name = OPT_TYPES), field("slice", "subscript").has(field("value", ["name", "attribute"], qualified_name = TYPE_CTORS), field("slice", ["name", "attribute"], qualified_name = "builtins.BaseException")))
    return param_at(1, ann)

def arm16():
    b = field("annotation", "bin-op", op = "|").has(field("left", "subscript").has(field("value", ["name", "attribute"], qualified_name = TYPE_CTORS), field("slice", ["name", "attribute"], qualified_name = "builtins.BaseException")))
    return param_at(1, b)

def arm17():
    b = field("annotation", "bin-op", op = "|").has(field("left", "constant", text = "None"), field("right", "subscript").has(field("value", ["name", "attribute"], qualified_name = TYPE_CTORS), field("slice", ["name", "attribute"], qualified_name = "builtins.BaseException")))
    return param_at(1, b)

def arm18():
    ann = field("annotation", "subscript").has(field("value", ["name", "attribute"], qualified_name = UNION_TYPES), field("slice", "tuple").has(field("elts", "subscript").has(field("value", ["name", "attribute"], qualified_name = TYPE_CTORS), field("slice", ["name", "attribute"], qualified_name = "builtins.BaseException")), field("elts", "constant", text = "None").first()).count(field("elts"), 2))
    return param_at(1, ann)

def arm19():
    ann = field("annotation", "subscript").has(field("value", ["name", "attribute"], qualified_name = OPT_TYPES), field("slice", ["name", "attribute"], qualified_name = "builtins.BaseException"))
    return param_at(2, ann)

def arm20():
    b = field("annotation", "bin-op", op = "|").has(field("left", ["name", "attribute"], qualified_name = "builtins.BaseException"))
    return param_at(2, b)

def arm21():
    b = field("annotation", "bin-op", op = "|").has(field("left", "constant", text = "None"), field("right", ["name", "attribute"], qualified_name = "builtins.BaseException"))
    return param_at(2, b)

def arm22():
    ann = field("annotation", "subscript").has(field("value", ["name", "attribute"], qualified_name = UNION_TYPES), field("slice", "tuple").has(field("elts", ["name", "attribute"], qualified_name = "builtins.BaseException"), field("elts", "constant", text = "None").first()).count(field("elts"), 2))
    return param_at(2, ann)

def arm23():
    ann = field("annotation", "subscript").has(field("value", ["name", "attribute"], qualified_name = OPT_TYPES), field("slice", ["name", "attribute"], qualified_name = "types.TracebackType"))
    return param_at(3, ann)

def arm24():
    b = field("annotation", "bin-op", op = "|").has(field("left", ["name", "attribute"], qualified_name = "types.TracebackType"))
    return param_at(3, b)

def arm25():
    b = field("annotation", "bin-op", op = "|").has(field("left", "constant", text = "None"), field("right", ["name", "attribute"], qualified_name = "types.TracebackType"))
    return param_at(3, b)

def arm26():
    ann = field("annotation", "subscript").has(field("value", ["name", "attribute"], qualified_name = UNION_TYPES), field("slice", "tuple").has(field("elts", ["name", "attribute"], qualified_name = "types.TracebackType"), field("elts", "constant", text = "None").first()).count(field("elts"), 2))
    return param_at(3, ann)

def arm27():
    a = field("args", "arguments")
    return select.ast(["function-def", "async-function-def"]).has(
        field("decorator-list", "decorator").has(child(["name", "attribute"], qualified_name = OVERLOAD_DECS)).first(),
        a.no(child("parameter-with-default").count(after("parameter-with-default"), 3)),
    ).emit(a)

def arm28():
    x = contains("*")
    return select.ast(["function-def", "async-function-def"]).has(
        field("decorator-list", "decorator").has(child(["name", "attribute"], qualified_name = OVERLOAD_DECS)).first(),
        field("args", "arguments").has(x),
    ).emit(x)

def arm29():
    a = field("args", "arguments")
    ov = field("decorator-list", "decorator").has(child(["name", "attribute"], qualified_name = OVERLOAD_DECS))
    return select.ast("class-def").has(
        field("body", "function-def").has(field("name", "identifier", text = "__exit__"), ov, a.no(child("star"), child("doublestar")).count(child("parameter-with-default"), 4)),
    ).count(
        field("body", "function-def").has(field("name", "identifier", text = "__exit__"), ov),
        2,
    ).count(
        field("body", "function-def").has(
            field("name", "identifier", text = "__exit__"),
            ov,
            field("args", "arguments").no(
                field("vararg"),
                field("kwarg"),
                child("star"),
                child("doublestar"),
                child("parameter-with-default").count(after("parameter-with-default"), gt(0)).has(child("arg").no(field("annotation"))),
            ).count(child("parameter-with-default"), 4),
        ),
        2,
    ).emit(a)

def arm30():
    a = field("args", "arguments")
    ov = field("decorator-list", "decorator").has(child(["name", "attribute"], qualified_name = OVERLOAD_DECS))
    return select.ast("class-def").has(
        field("body", "async-function-def").has(field("name", "identifier", text = "__aexit__"), ov, a.no(child("star"), child("doublestar")).count(child("parameter-with-default"), 4)),
    ).count(
        field("body", "async-function-def").has(field("name", "identifier", text = "__aexit__"), ov),
        2,
    ).count(
        field("body", "async-function-def").has(
            field("name", "identifier", text = "__aexit__"),
            ov,
            field("args", "arguments").no(
                field("vararg"),
                field("kwarg"),
                child("star"),
                child("doublestar"),
                child("parameter-with-default").count(after("parameter-with-default"), gt(0)).has(child("arg").no(field("annotation"))),
            ).count(child("parameter-with-default"), 4),
        ),
        2,
    ).emit(a)

def arm31(branch):
    a = field("args", "arguments")
    a1 = field("annotation", ["constant", "name", "attribute"])
    a2 = field("annotation", ["constant", "name", "attribute"])
    a3 = field("annotation", ["constant", "name", "attribute"])
    base = select.ast(["function-def", "async-function-def"]).has(field("decorator-list", "decorator").has(child(["name", "attribute"], qualified_name = OVERLOAD_DECS)), a.has(child("parameter-with-default").has(child("arg").has(a1)).count(after("parameter-with-default"), 1).first(), child("parameter-with-default").has(child("arg").has(a2)).count(after("parameter-with-default"), 2).first(), child("parameter-with-default").has(child("arg").has(a3)).count(after("parameter-with-default"), 3).first()))
    if branch == 0:
        return base.has(a1.text.is_("None"), a2.text.is_("None"), a3.text.is_("None")).emit(a)
    elif branch == 1:
        return base.has(a1.text.is_("None"), a2.text.is_("None"), a3.qualified_name.is_(UNUSED_TYPES)).emit(a)
    elif branch == 2:
        return base.has(a1.text.is_("None"), a2.qualified_name.is_(UNUSED_TYPES), a3.text.is_("None")).emit(a)
    elif branch == 3:
        return base.has(a1.text.is_("None"), a2.qualified_name.is_(UNUSED_TYPES), a3.qualified_name.is_(UNUSED_TYPES)).emit(a)
    elif branch == 4:
        return base.has(a1.qualified_name.is_(UNUSED_TYPES), a2.text.is_("None"), a3.text.is_("None")).emit(a)
    elif branch == 5:
        return base.has(a1.qualified_name.is_(UNUSED_TYPES), a2.text.is_("None"), a3.qualified_name.is_(UNUSED_TYPES)).emit(a)
    elif branch == 6:
        return base.has(a1.qualified_name.is_(UNUSED_TYPES), a2.qualified_name.is_(UNUSED_TYPES), a3.text.is_("None")).emit(a)
    else:
        return base.has(a1.qualified_name.is_(UNUSED_TYPES), a2.qualified_name.is_(UNUSED_TYPES), a3.qualified_name.is_(UNUSED_TYPES)).emit(a)

def arm32():
    a = field("args", "arguments")
    return select.ast(["function-def", "async-function-def"]).has(field("decorator-list", "decorator").has(child(["name", "attribute"], qualified_name = OVERLOAD_DECS)), a.has(child("parameter-with-default").has(child("arg").has(field("annotation", "subscript").has(field("value", ["name", "attribute"], qualified_name = TYPE_CTORS), field("slice", ["name", "attribute"], qualified_name = "builtins.BaseException")))).count(after("parameter-with-default"), 1), child("parameter-with-default").has(child("arg").has(field("annotation", ["name", "attribute"], qualified_name = ["builtins.BaseException", "builtins.object", "_typeshed.Unused"]))).count(after("parameter-with-default"), 2).first(), child("parameter-with-default").has(child("arg").has(field("annotation", ["name", "attribute"], qualified_name = ["types.TracebackType", "builtins.object", "_typeshed.Unused"]))).count(after("parameter-with-default"), 3).first())).emit(a)

def arm33():
    a = field("args", "arguments")
    return select.ast(["function-def", "async-function-def"]).has(field("decorator-list", "decorator").has(child(["name", "attribute"], qualified_name = OVERLOAD_DECS)), a.has(child("parameter-with-default").has(child("arg").has(field("annotation", ["name", "attribute"], qualified_name = UNUSED_TYPES))).count(after("parameter-with-default"), 1), child("parameter-with-default").has(child("arg").has(field("annotation", ["name", "attribute"], qualified_name = ["builtins.BaseException", "builtins.object", "_typeshed.Unused"]))).count(after("parameter-with-default"), 2).first(), child("parameter-with-default").has(child("arg").has(field("annotation", ["name", "attribute"], qualified_name = ["types.TracebackType", "builtins.object", "_typeshed.Unused"]))).count(after("parameter-with-default"), 3).first())).emit(a)

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
        arm3(),
        arm4(),
        arm5(),
        arm6(),
        arm7(),
        arm8(),
        arm9(),
        arm10(),
        arm11(),
        arm12(),
        arm13(),
        arm29(),
        arm30(),
    ],
    unless = [arm14(), arm15(), arm16(), arm17(), arm18(), arm19(), arm20(), arm21(), arm22(), arm23(), arm24(), arm25(), arm26(), arm27(), arm28()] + [arm31(branch) for branch in range(8)] + [arm32(), arm33()],
    suppress = suppress(["PYI036"]),
)
