load("python/ruff/noqa-directives.star", "suppress")

TV_QNS = ["typing.TypeVar", "typing_extensions.TypeVar", "typing.ParamSpec", "typing_extensions.ParamSpec", "_typeshed.TypeVar", "_typeshed.ParamSpec"]

def kw_true(name):
    return child("keyword").has(field("arg", "identifier", text = name), field("value", "constant", text = "True").first())

def tv_call(args_b, extra_conds):
    f = field("func", ["name", "attribute"], qualified_name = TV_QNS)
    return select.ast("call").has(f, parent("assign"), args_b).has(*extra_conds).emit(f)

def arm0():
    s = child("constant")
    return tv_call(
        child("call-arguments").has(s.has(child("string-part")).no(after())).no(
            child("keyword").has(field("arg", "identifier", text = "name")),
            kw_true("covariant"),
        ),
        [s.string_decoded.matches(r"_co$")],
    )

def arm1():
    s = child("constant")
    return tv_call(
        child("call-arguments").has(s.has(child("string-part")).no(after())).no(
            child("keyword").has(field("arg", "identifier", text = "name")),
            kw_true("contravariant"),
        ),
        [s.string_decoded.matches(r"_contra$")],
    )

def arm2():
    s = child("constant")
    return tv_call(
        child("call-arguments").has(
            s.has(child("string-part")).no(after()),
            kw_true(["covariant", "contravariant"]).first(),
        ).no(child("keyword").has(field("arg", "identifier", text = "name"))),
        [s.string_decoded.matches(not_(r"_(?:co|contra)$"))],
    )

def arm3():
    s = field("value", "constant")
    return tv_call(
        child("call-arguments").has(
            child("keyword").has(field("arg", "identifier", text = "name"), s.has(child("string-part")).first()),
        ).no(kw_true("covariant")),
        [s.string_decoded.matches(r"_co$")],
    )

def arm4():
    s = field("value", "constant")
    return tv_call(
        child("call-arguments").has(
            child("keyword").has(field("arg", "identifier", text = "name"), s.has(child("string-part")).first()),
        ).no(kw_true("contravariant")),
        [s.string_decoded.matches(r"_contra$")],
    )

def arm5():
    s = field("value", "constant")
    return tv_call(
        child("call-arguments").has(
            child("keyword").has(field("arg", "identifier", text = "name"), s.has(child("string-part")).first()),
            kw_true(["covariant", "contravariant"]).first(),
        ),
        [s.string_decoded.matches(not_(r"_(?:co|contra)$"))],
    )

def arm7():
    f = field("func", ["name", "attribute"], qualified_name = TV_QNS)
    return select.ast("call").has(
        f,
        parent("assign"),
        child("call-arguments").has(kw_true("covariant").first(), kw_true("contravariant").first()),
    ).emit(f)

QUERY = query(
    [arm0(), arm1(), arm2(), arm3(), arm4(), arm5()],
    unless = arm7(),
    suppress = suppress(["PLC0105"]),
)
