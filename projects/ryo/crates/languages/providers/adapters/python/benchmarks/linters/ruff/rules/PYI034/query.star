load("python/ruff/noqa-directives.star", "suppress")

SELF_METHODS = [
    "__enter__", "__new__", "__iadd__", "__isub__", "__imul__", "__imatmul__",
    "__itruediv__", "__ifloordiv__", "__imod__", "__ipow__", "__ilshift__",
    "__irshift__", "__iand__", "__ixor__", "__ior__",
]
ITER_BASES = ["typing.Iterator", "collections.abc.Iterator"]
ITER_RETS = ["typing.Iterator", "collections.abc.Iterator", "typing.Iterable", "collections.abc.Iterable"]
AITER_BASES = ["typing.AsyncIterator", "collections.abc.AsyncIterator"]
AITER_RETS = ["typing.AsyncIterator", "collections.abc.AsyncIterator", "typing.AsyncIterable", "collections.abc.AsyncIterable"]
META_BASES = ["builtins.type", "abc.ABCMeta", "enum.EnumMeta", "enum.EnumType"]
FN_KINDS = ["function-def", "async-function-def"]

def has_pos_param():
    return field("args", "arguments").has(child("parameter-with-default").no(after("star"))).first()

def arm0():
    cn = field("name", "identifier")
    mn = field("name", "identifier", text = SELF_METHODS)
    ret = field("returns", "name")
    return select.ast("class-def").has(cn, field("body", "function-def").has(mn, has_pos_param(), ret)).has(ret.static_name.is_(cn.text)).emit(mn)

def arm1():
    cn = field("name", "identifier")
    mn = field("name", "identifier", text = SELF_METHODS)
    ret = field("returns", "constant")
    return select.ast("class-def").has(cn, field("body", "function-def").has(mn, has_pos_param(), ret.has(child("string-part")))).has(ret.string_decoded.is_(cn.text)).emit(mn)

def arm2():
    cn = field("name", "identifier")
    mn = field("name", "identifier", text = "__aenter__")
    ret = field("returns", "name")
    return select.ast("class-def").has(cn, field("body", "async-function-def").has(mn, has_pos_param(), ret)).has(ret.static_name.is_(cn.text)).emit(mn)

def arm3():
    cn = field("name", "identifier")
    mn = field("name", "identifier", text = "__aenter__")
    ret = field("returns", "constant")
    return select.ast("class-def").has(cn, field("body", "async-function-def").has(mn, has_pos_param(), ret.has(child("string-part")))).has(ret.string_decoded.is_(cn.text)).emit(mn)

def arm_iter(method, bases, rets, is_sub_base, ret_mode):
    cn = field("name", "identifier")
    mn = field("name", "identifier", text = method)
    base_b = child("subscript").has(field("value", ["name", "attribute"], qualified_name = bases).first()) if is_sub_base else child(["name", "attribute"], qualified_name = bases)
    if ret_mode == "self":
        ret = field("returns", "name")
        return select.ast("class-def").has(cn, field("body", "function-def").has(mn, has_pos_param(), ret), child("call-arguments").has(base_b).first()).has(ret.static_name.is_(cn.text)).emit(mn)
    elif ret_mode == "sub":
        return select.ast("class-def").has(cn, field("body", "function-def").has(mn, has_pos_param(), field("returns", "subscript").has(field("value", ["name", "attribute"], qualified_name = rets).first())), child("call-arguments").has(base_b).first()).emit(mn)
    return select.ast("class-def").has(cn, field("body", "function-def").has(mn, has_pos_param(), field("returns", ["name", "attribute"], qualified_name = rets)), child("call-arguments").has(base_b).first()).emit(mn)

def arm_iter_inherited(method, bases, rets):
    mn = field("name", "identifier", text = method)
    return select.ast("class-def").has(
        field("name", "identifier"),
        field("body", "function-def").has(mn, has_pos_param(), field("returns", "subscript").has(field("value", ["name", "attribute"], qualified_name = rets).first())),
        child("call-arguments").has(child("name").has(declaration("class-def").has(child("call-arguments").has(child("subscript").has(field("value", ["name", "attribute"], qualified_name = bases).first())).first()))).first(),
    ).emit(mn)

def arm12():
    mn = field("name", "identifier", text = ["__enter__", "__aenter__", "__new__", "__iter__", "__aiter__"])
    return select.ast("class-def").has(
        field("decorator-list", "decorator").has(child(["name", "attribute"], qualified_name = ["typing.final", "typing_extensions.final"])).first(),
        field("body", FN_KINDS).has(mn),
    ).emit(mn)

def arm13():
    mn = field("name", "identifier")
    return select.ast("class-def").has(
        child("call-arguments").has(child("name").has(declaration("class-def").has(child("call-arguments").has(child(["name", "attribute"], qualified_name = META_BASES)).first()))).first(),
        field("body", FN_KINDS).has(mn),
    ).emit(mn)

def arm14(is_sub):
    mn = field("name", "identifier")
    aname = field("attr", "identifier")
    attr_b = child("attribute").has(
        aname,
        field("value", "name").has(
            declaration("class-def").has(
                field("body", "class-def").has(
                    field("name", "identifier", text = aname.text),
                    child("call-arguments").has(child(["name", "attribute"], qualified_name = META_BASES)).first(),
                ).first(),
            ),
        ).first(),
    )
    if is_sub:
        base_b = child("subscript").has(field("value", "attribute").has(
            aname,
            field("value", "name").has(
                declaration("class-def").has(
                    field("body", "class-def").has(
                        field("name", "identifier", text = aname.text),
                        child("call-arguments").has(child(["name", "attribute"], qualified_name = META_BASES)).first(),
                    ).first(),
                ),
            ).first(),
        ).first())
    else:
        base_b = attr_b
    return select.ast("class-def").has(
        child("call-arguments").has(base_b).first(),
        field("body", FN_KINDS).has(mn),
    ).emit(mn)

def arm16():
    mn = field("name", "identifier")
    mid = field("attr", "identifier")
    aname = field("attr", "identifier")
    return select.ast("class-def").has(
        child("call-arguments").has(
            child("attribute").has(
                aname,
                field("value", "attribute").has(
                    mid,
                    field("value", "name").has(
                        declaration("class-def").has(
                            field("body", "class-def").has(
                                field("name", "identifier", text = mid.text),
                                field("body", "class-def").has(
                                    field("name", "identifier", text = aname.text),
                                    child("call-arguments").has(child(["name", "attribute"], qualified_name = META_BASES)).first(),
                                ).first(),
                            ).first(),
                        ),
                    ).first(),
                ).first(),
            ),
        ).first(),
        field("body", FN_KINDS).has(mn),
    ).emit(mn)

def arm17():
    mn = field("name", "identifier")
    return select.ast("class-def").has(
        child("call-arguments").has(child(["name", "attribute"], qualified_name = META_BASES)).first(),
        field("body", FN_KINDS).has(mn),
    ).emit(mn)

def arm18():
    mn = field("name", "identifier")
    return select.ast("class-def").has(
        child("call-arguments").has(child("subscript").has(field("value", ["name", "attribute"], qualified_name = META_BASES).first())).first(),
        field("body", FN_KINDS).has(mn),
    ).emit(mn)

def arm19():
    mn = field("name", "identifier")
    return select.ast("class-def").has(
        child("call-arguments").has(
            child("call").has(
                field("func", ["name", "attribute"], qualified_name = "builtins.type"),
                child("call-arguments").has(child(not_("keyword")).no(after(not_("keyword"))).first()),
            ),
        ).first(),
        field("body", FN_KINDS).has(mn),
    ).emit(mn)

def arm22(branch):
    mn = field("name", "identifier")
    pw1 = child("parameter-with-default")
    p1 = child("arg")
    pw2 = child("parameter-with-default", start = gt(pw1.start))
    p2 = child("arg")
    a2 = field("annotation", ["name", "attribute", "subscript"])
    pw3 = child("parameter-with-default", start = gt(pw2.start))
    p3 = child("arg")
    a3 = field("annotation", ["name", "attribute", "subscript"])
    base = select.ast("class-def").has(
        field("body", FN_KINDS).has(mn),
        field("body", "function-def").has(
            field("name", "identifier", text = "__new__"),
            field("args", "arguments").has(
                pw1.has(p1.has(field("annotation", ["name", "attribute"], qualified_name = "builtins.str")).first()).first(),
                pw2.has(p2.has(a2).first()).first(),
                pw3.has(p3.has(a3).first()).first(),
            ),
        ).first(),
    )
    if branch == 0:
        return base.has(a2.qualified_name.is_("builtins.tuple"), a3.qualified_name.is_("builtins.dict")).emit(mn)
    elif branch == 1:
        return base.has(a2.qualified_name.is_("builtins.tuple"), a3.text.starts_with("dict[")).emit(mn)
    elif branch == 2:
        return base.has(a2.qualified_name.is_("builtins.tuple"), a3.text.starts_with("builtins.dict[")).emit(mn)
    elif branch == 3:
        return base.has(a2.text.starts_with("tuple["), a3.qualified_name.is_("builtins.dict")).emit(mn)
    elif branch == 4:
        return base.has(a2.text.starts_with("tuple["), a3.text.starts_with("dict[")).emit(mn)
    elif branch == 5:
        return base.has(a2.text.starts_with("tuple["), a3.text.starts_with("builtins.dict[")).emit(mn)
    elif branch == 6:
        return base.has(a2.text.starts_with("builtins.tuple["), a3.qualified_name.is_("builtins.dict")).emit(mn)
    elif branch == 7:
        return base.has(a2.text.starts_with("builtins.tuple["), a3.text.starts_with("dict[")).emit(mn)
    return base.has(a2.text.starts_with("builtins.tuple["), a3.text.starts_with("builtins.dict[")).emit(mn)

def arm23():
    mn = field("name", "identifier")
    return select.ast(FN_KINDS).has(
        mn,
        field("decorator-list", "decorator").has(child(["name", "attribute"], qualified_name = ["abc.abstractmethod", "abc.abstractclassmethod", "abc.abstractstaticmethod", "builtins.staticmethod", "typing.overload", "typing_extensions.overload"])),
    ).emit(mn)

QUERY = query(
    [
        arm0(), arm1(), arm2(), arm3(),
        arm_iter("__iter__", ITER_BASES, ITER_RETS, False, "self"),
        arm_iter("__iter__", ITER_BASES, ITER_RETS, True, "self"),
        arm_iter("__iter__", ITER_BASES, ITER_RETS, True, "sub"),
        arm_iter("__iter__", ITER_BASES, ITER_RETS, False, "name"),
        arm_iter("__aiter__", AITER_BASES, AITER_RETS, False, "self"),
        arm_iter("__aiter__", AITER_BASES, AITER_RETS, True, "self"),
        arm_iter("__aiter__", AITER_BASES, AITER_RETS, True, "sub"),
        arm_iter("__aiter__", AITER_BASES, AITER_RETS, False, "name"),
        arm_iter_inherited("__iter__", ITER_BASES, ITER_RETS),
        arm_iter_inherited("__aiter__", AITER_BASES, AITER_RETS),
    ],
    unless = [arm12(), arm13(), arm14(False), arm14(True), arm16(), arm17(), arm18(), arm19()] + [arm22(b) for b in range(9)] + [arm23()],
    suppress = suppress(["PYI034"]),
)
