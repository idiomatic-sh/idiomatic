load("python/ruff/noqa-directives.star", "suppress")

TYPE_ALIAS = ["typing.TypeAlias", "typing_extensions.TypeAlias"]
TYPE_CHECKING = ["typing.TYPE_CHECKING", "typing_extensions.TYPE_CHECKING"]
BUILTINS = [
    "int", "str", "float", "bool", "bytes", "list", "dict", "set", "tuple",
    "frozenset", "object", "type", "complex", "range", "slice", "bytearray", "memoryview",
]
FN_OUTSIDE = ["function-def", "async-function-def", "lambda"]

def decl_in_tc(guard):
    return declaration().has(
        guard.has(
            field("test", ["name", "attribute"], qualified_name = TYPE_CHECKING),
            parent(["module", "class-def"]),
        ),
    )

def arm0(branch):
    stmt = select.glob("**", path_matches = not_(r"\.pyi$")).ast("ann-assign")
    guard = ancestor("if", outside = FN_OUTSIDE)
    r = contains("name", static_name = not_(BUILTINS))
    base = stmt.has(
        field("annotation", ["name", "attribute"], qualified_name = TYPE_ALIAS),
        field("value").has(r.has(decl_in_tc(guard))).first(),
    ).no(ancestor(FN_OUTSIDE)).has(r.binding_id.is_(ge(guard.start)), r.binding_id.is_(lt(guard.end)))
    if branch == 0:
        return base.has(stmt.start.is_(lt(guard.start))).emit(r)
    return base.has(stmt.start.is_(ge(guard.end))).emit(r)

def arm1(branch):
    stmt = select.glob("**", path_matches = not_(r"\.pyi$")).ast("ann-assign")
    guard = ancestor("if", outside = FN_OUTSIDE)
    r = field("value", "name", static_name = not_(BUILTINS))
    base = stmt.has(
        field("annotation", ["name", "attribute"], qualified_name = TYPE_ALIAS),
        r.has(decl_in_tc(guard)).first(),
    ).no(ancestor(FN_OUTSIDE)).has(r.binding_id.is_(ge(guard.start)), r.binding_id.is_(lt(guard.end)))
    if branch == 0:
        return base.has(stmt.start.is_(lt(guard.start))).emit(r)
    return base.has(stmt.start.is_(ge(guard.end))).emit(r)

def arm2():
    stmt = select.glob("**", path_matches = not_(r"\.pyi$")).ast("ann-assign")
    guard = ancestor("if", outside = FN_OUTSIDE)
    r = field("value", "name")
    del_stmt = field("body", "delete")
    return stmt.has(
        field("annotation", ["name", "attribute"], qualified_name = TYPE_ALIAS),
        r.has(
            declaration().has(
                guard.has(
                    field("test", ["name", "attribute"], qualified_name = TYPE_CHECKING),
                    parent(["module", "class-def"]).has(
                        del_stmt.has(field("targets", "name", binding_id = r.binding_id)).first(),
                    ),
                ),
            ),
        ).first(),
    ).no(ancestor(FN_OUTSIDE)).has(del_stmt.start.is_(lt(guard.start)), stmt.start.is_(ge(guard.end))).emit(r)

def arm3():
    ann = field("annotation", ["name", "attribute"], qualified_name = TYPE_ALIAS)
    r = contains("name")
    return select.glob("**", path_matches = not_(r"\.pyi$")).ast("ann-assign").has(ann, field("value").has(r).first()).no(ancestor(FN_OUTSIDE)).has(r.binding_id.is_(gt(r.start))).emit(r)

def arm4():
    ann = field("annotation", ["name", "attribute"], qualified_name = TYPE_ALIAS)
    r = field("value", "name")
    return select.glob("**", path_matches = not_(r"\.pyi$")).ast("ann-assign").has(ann, r.first()).no(ancestor(FN_OUTSIDE)).has(r.binding_id.is_(gt(r.start))).emit(r)

def arm5():
    r = field("value", "name")
    cls = field("body", "class-def")
    return select.ast("module").has(
        cls.has(field("body", "ann-assign").has(r.first())),
        field("body", ["class-def", "function-def", "async-function-def"], static_name = r.static_name, start = lt(cls.start)).first(),
    ).emit(r)

def arm6():
    r = field("value", "name")
    cls = field("body", "class-def")
    return select.ast("module").has(
        cls.has(field("body", "ann-assign").has(r.first())),
        field("body", "assign", start = lt(cls.start)).has(field("targets", "name", static_name = r.static_name)).first(),
    ).emit(r)

def arm7():
    r = field("value", "name")
    cls = field("body", "class-def")
    return select.ast("module").has(
        cls.has(field("body", "ann-assign").has(r.first())),
        field("body", ["import", "import-from"], start = lt(cls.start)).has(field("names", "alias", static_name = r.static_name)).first(),
    ).emit(r)

def arm8():
    r = field("func", "name")
    return select.ast("call").has(r).emit(r)

def arm9():
    lf = field("value", ["name", "attribute"])
    r = contains("name")
    return select.ast("subscript").has(lf.first(), field("slice").has(r)).has(lf.qualified_name.is_(["typing.Literal", "typing_extensions.Literal"])).emit(r)

def arm10():
    lf = field("value", ["name", "attribute"])
    r = field("slice", "name")
    return select.ast("subscript").has(lf.first(), r).has(lf.qualified_name.is_(["typing.Literal", "typing_extensions.Literal"])).emit(r)

def arm11():
    af = field("value", ["name", "attribute"])
    e = field("elts")
    r = contains("name")
    return select.ast("subscript").has(af.first(), field("slice", "tuple").has(e.has(r))).has(af.qualified_name.is_(["typing.Annotated", "typing_extensions.Annotated"]), e.field_index.is_(ge(1))).emit(r)

def arm12():
    af = field("value", ["name", "attribute"])
    r = field("elts", "name")
    return select.ast("subscript").has(af.first(), field("slice", "tuple").has(r)).has(af.qualified_name.is_(["typing.Annotated", "typing_extensions.Annotated"]), r.field_index.is_(ge(1))).emit(r)

QUERY = query(
    [arm0(0), arm0(1), arm1(0), arm1(1), arm2(), arm3(), arm4()],
    unless = [arm5(), arm6(), arm7(), arm8(), arm9(), arm10(), arm11(), arm12()],
    suppress = suppress(["TC007"]),
)
