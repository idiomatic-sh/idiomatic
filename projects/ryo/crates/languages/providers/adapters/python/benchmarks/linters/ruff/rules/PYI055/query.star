load("python/ruff/noqa-directives.star", "suppress")

UNION_QNS = ["typing.Union", "typing_extensions.Union"]
TYPE_OUT = ["call", "list", "dict", "set"]
NOT_PYI = not_(r"\.pyi$")

def type_sub():
    return contains("subscript", outside = TYPE_OUT).has(
        field("value", ["name", "attribute"], qualified_name = "builtins.type"),
        field("slice", not_("tuple")),
    )

def union_sub(sel):
    return sel.has(field("value", ["name", "attribute"], qualified_name = UNION_QNS)).count(type_sub(), gt(1))

def tc_if_name():
    return ancestor("if").has(field("test", ["name", "attribute"], text = "TYPE_CHECKING"))

def tc_if_attr():
    return ancestor("if").has(field("test", "attribute", ends_with = ".TYPE_CHECKING"))

def future_ann():
    return field("body", "import-from").has(
        field("module", "identifier", text = "__future__"),
        field("names", "alias").has(field("name", "identifier", text = "annotations")),
    )

def arm_union_future():
    t = contains("subscript", outside = TYPE_OUT).has(
        field("value", ["name", "attribute"], qualified_name = "builtins.type"),
        field("slice", not_("tuple")),
    )
    u = ancestor("subscript", outside = TYPE_OUT).has(
        field("value", ["name", "attribute"], qualified_name = UNION_QNS),
    )
    return select.glob("**", path_matches = NOT_PYI).ast("module").has(
        future_ann().first(),
        t.has(u),
    ).has(distinct_count(series_start(t)).is_(gt(1))).emit(u)

def arm0():
    u = select.ast(["bin-op", "subscript"])
    inner_sub = ancestor("subscript")
    ts = contains("subscript")
    return u.has(
        ts.has(
            field("value", ["name", "attribute"], qualified_name = "builtins.type"),
            inner_sub.has(field("value", ["name", "attribute"], qualified_name = not_(["typing.Union", "typing_extensions.Union", "builtins.type"]))),
        ),
    ).has(inner_sub.start.is_(gt(u.start)))

def arm1():
    u = field("left", ["bin-op", "subscript"])
    return select.ast("bin-op", tag = "vbar").has(u).emit(u)

def arm2():
    u = field("right", ["bin-op", "subscript"])
    return select.ast("bin-op", tag = "vbar").has(u).emit(u)

def arm3():
    u = field("elts", ["bin-op", "subscript"])
    return select.ast("subscript").has(field("value", ["name", "attribute"], qualified_name = UNION_QNS), field("slice", "tuple").has(u)).emit(u)

def arm4():
    u = field("slice", ["bin-op", "subscript"])
    return select.ast("subscript").has(field("value", ["name", "attribute"], qualified_name = UNION_QNS), u).emit(u)

def arm5():
    u = field("value", ["bin-op", "subscript"])
    return select.ast("ann-assign").has(u).no(tc_if_name(), tc_if_attr()).emit(u)

def arm6():
    u = contains(["bin-op", "subscript"])
    return select.ast("ann-assign").has(field("value").has(u)).no(tc_if_name(), tc_if_attr()).emit(u)

QUERY = query(
    [
        union_sub(select.glob("**", path_suffixes = ".pyi").ast("subscript")),
        union_sub(select.glob("**", path_matches = NOT_PYI).ast("subscript").has(tc_if_name())),
        union_sub(select.glob("**", path_matches = NOT_PYI).ast("subscript").has(tc_if_attr())),
        union_sub(select.glob("**", path_matches = NOT_PYI).ast("subscript").has(ancestor(["type-alias", "type-var", "type-var-tuple", "param-spec"]))),
        union_sub(select.glob("**", path_matches = NOT_PYI).ast("subscript").has(ancestor("ann-assign").has(ancestor(["function-def", "async-function-def"], outside = "class-def")))),
        arm_union_future(),
        select.ast("bin-op", tag = "vbar").count(type_sub(), gt(1)),
    ],
    unless = [
        arm0(),
        arm1(),
        arm2(),
        arm3(),
        arm4(),
        arm5(),
        arm6(),
        select.ast("bin-op", op = "|").no(tc_if_name(), tc_if_attr(), ancestor("type-alias"), ancestor(["type-var", "type-var-tuple", "param-spec"]), ancestor("ann-assign"), ancestor("arg"), ancestor(["function-def", "async-function-def"]).has(field("returns"))),
        select.ast("subscript").has(field("value", ["name", "attribute"], qualified_name = UNION_QNS)).no(tc_if_name(), tc_if_attr(), ancestor("type-alias"), ancestor(["type-var", "type-var-tuple", "param-spec"]), ancestor("ann-assign"), ancestor("arg"), ancestor(["function-def", "async-function-def"]).has(field("returns"))),
        select.glob("**", path_matches = NOT_PYI).ast("bin-op", op = "|").no(tc_if_name(), tc_if_attr(), ancestor("type-alias"), ancestor(["type-var", "type-var-tuple", "param-spec"]), ancestor("ann-assign").has(ancestor(["function-def", "async-function-def"], outside = "class-def")), ancestor("module").has(future_ann())),
    ],
    suppress = suppress(["PYI055"]),
)
