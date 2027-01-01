load("python/ruff/noqa-directives.star", "suppress")

TV_QNS = ["typing.TypeVar", "typing_extensions.TypeVar", "typing.TypeVarTuple", "typing_extensions.TypeVarTuple", "typing.ParamSpec", "typing_extensions.ParamSpec"]
TYPE_ALIAS_QNS = ["typing.TypeAlias", "typing_extensions.TypeAlias"]
TYPE_ALIAS_TYPE_QNS = ["typing.TypeAliasType", "typing_extensions.TypeAliasType"]

def arm0():
    return select.ast("ann-assign").has(
        field("annotation", ["name", "attribute"], qualified_name = TYPE_ALIAS_QNS).first(),
        field("target", "name"),
        field("value"),
    )

def arm1():
    t = field("targets", "name")
    s = child("constant")
    return select.ast("assign").has(
        field("value", "call").has(
            field("func", ["name", "attribute"], qualified_name = TYPE_ALIAS_TYPE_QNS).first(),
            child("call-arguments").has(s).no(child("keyword")),
        ).first(),
        t,
    ).count(field("targets"), 1).has(s.field_index.is_(0), s.string_decoded.is_(t.static_name))

def arm2():
    t = field("targets", "name")
    s = child("constant")
    return select.ast("assign").has(
        field("value", "call").has(
            field("func", ["name", "attribute"], qualified_name = TYPE_ALIAS_TYPE_QNS).first(),
            child("call-arguments").has(
                s.first(),
                child("keyword").has(field("arg", "identifier", text = "type_params"), field("value", "tuple").no(field("elts", not_("name"))).first()).first(),
            ).first(),
        ).first(),
        t,
    ).count(field("targets"), 1).has(s.field_index.is_(0), s.string_decoded.is_(t.static_name))

def tv_with_default(tv_stmt):
    return declaration("name").has(
        tv_stmt.has(
            parent("module"),
            field("value", "call").has(
                field("func", ["name", "attribute"], qualified_name = TV_QNS).first(),
                child("call-arguments").has(child("keyword").has(field("arg", "identifier", text = "default"))),
            ).first(),
        ),
    )

def arm3():
    stmt = select.ast("ann-assign")
    tv_stmt = parent("assign")
    return stmt.has(
        field("annotation", ["name", "attribute"], qualified_name = TYPE_ALIAS_QNS).first(),
        parent("module"),
        field("value", not_("constant")).has(contains("name").has(tv_with_default(tv_stmt))).first(),
    ).has(tv_stmt.start.is_(lt(stmt.start)))

def arm4():
    stmt = select.ast("assign")
    tv_stmt = parent("assign")
    return stmt.has(
        parent("module"),
        field("value", "call").has(
            field("func", ["name", "attribute"], qualified_name = TYPE_ALIAS_TYPE_QNS).first(),
            child("call-arguments").has(
                child("keyword").has(
                    field("arg", "identifier", text = "type_params"),
                    field("value", "tuple").has(field("elts", "name").has(tv_with_default(tv_stmt))).first(),
                ),
            ),
        ).first(),
    ).has(tv_stmt.start.is_(lt(stmt.start)))

QUERY = query(
    [arm0(), arm1(), arm2()],
    unless = [arm3(), arm4()],
    suppress = suppress(["UP040"]),
)
