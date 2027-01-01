load("python/ruff/noqa-directives.star", "suppress")

GENERIC_QNS = ["typing.Generic", "typing_extensions.Generic"]
TV_QNS = ["typing.TypeVar", "typing_extensions.TypeVar", "typing.TypeVarTuple", "typing_extensions.TypeVarTuple", "typing.ParamSpec", "typing_extensions.ParamSpec"]

def arm0():
    cls = select.ast("class-def")
    base = child("subscript")
    gf = field("value", ["name", "attribute"])
    return cls.has(child("call-arguments").has(base.has(gf))).no(ancestor("class-def"), field("type-params")).has(cls.scope_id.is_(0), gf.qualified_name.is_(GENERIC_QNS)).emit(base)

def arm1():
    base = child("subscript")
    t2 = field("elts", "name")
    t1 = field("elts", "name", static_name = t2.static_name, start = lt(t2.start))
    return select.ast("class-def").has(
        child("call-arguments").has(base.has(field("slice", "tuple").has(t2, t1.first())).no(before(not_("keyword")))),
    ).emit(base)

def arm2():
    base2 = child("subscript")
    base1 = child("subscript", start = lt(base2.start))
    return select.ast("class-def").has(
        child("call-arguments").has(
            base2.has(field("value", ["name", "attribute"], qualified_name = GENERIC_QNS)),
            base1.has(field("value", ["name", "attribute"], qualified_name = GENERIC_QNS)).first(),
        ).first(),
    ).emit(base2)

def arm3():
    base = child("subscript")
    return select.ast("class-def").has(
        parent("module"),
        child("call-arguments").has(
            base.has(
                contains("name").has(
                    declaration("name").has(
                        parent("assign").has(
                            parent("module"),
                            field("value", "call").has(
                                field("func", ["name", "attribute"], qualified_name = TV_QNS),
                                child("call-arguments").has(child("keyword").has(field("arg", "identifier", text = "default"))),
                            ),
                        ),
                    ),
                ),
            ),
        ),
    ).emit(base)

QUERY = query(
    arm0(),
    unless = [arm1(), arm2(), arm3()],
    suppress = suppress(["UP046"]),
)
