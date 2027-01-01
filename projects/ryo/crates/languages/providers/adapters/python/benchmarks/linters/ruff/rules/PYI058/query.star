load("python/ruff/noqa-directives.star", "suppress")

DEF_OUT = ["function-def", "async-function-def", "class-def"]
GEN_QNS = ["typing.Generator", "typing_extensions.Generator", "collections.abc.Generator"]
AGEN_QNS = ["typing.AsyncGenerator", "typing_extensions.AsyncGenerator", "collections.abc.AsyncGenerator"]
ANY_QNS = ["typing.Any", "typing_extensions.Any"]
NOT_PYI = not_(r"\.pyi$")

def single_param():
    return field("args", "arguments").no(
        field("vararg"),
        field("kwarg"),
        field("kwonlyargs"),
        field("kwonlyargs", "parameter-with-default"),
    ).count(contains("arg", outside = "lambda"), 1)

def arm_bare(branch):
    nm = "__iter__" if branch == 0 else "__aiter__"
    qns = GEN_QNS if branch == 0 else AGEN_QNS
    n = field("name", "identifier", text = nm)
    r = field("returns", ["name", "attribute"], qualified_name = qns)
    return select.ast("function-def").has(
        n,
        single_param(),
        r,
        nearest("class-def", outside = ["function-def", "async-function-def"]),
    ).emit(n)

def arm3(branch):
    n = field("name", "identifier", text = "__iter__")
    r = field("value", ["name", "attribute"], qualified_name = GEN_QNS)
    e1 = field("elts")
    e2 = field("elts")
    base = select.ast("function-def").has(
        n,
        single_param(),
        field("returns", "subscript").has(r.first(), field("slice", "tuple").has(e1, e2.last()).count(field("elts"), 3)),
        parent("class-def"),
    ).has(e1.field_index.is_(1), e2.field_index.is_(2))
    if branch == 0:
        return base.has(e1.text.is_("None"), e2.text.is_("None")).emit(n)
    elif branch == 1:
        return base.has(e1.text.is_("None"), e2.qualified_name.is_(ANY_QNS)).emit(n)
    elif branch == 2:
        return base.has(e1.qualified_name.is_(ANY_QNS), e2.text.is_("None")).emit(n)
    return base.has(e1.qualified_name.is_(ANY_QNS), e2.qualified_name.is_(ANY_QNS)).emit(n)

def arm4(branch):
    n = field("name", "identifier", text = "__aiter__")
    r = field("value", ["name", "attribute"], qualified_name = AGEN_QNS)
    e1 = field("elts")
    base = select.ast("function-def").has(
        n,
        single_param(),
        field("returns", "subscript").has(r.first(), field("slice", "tuple").has(e1).count(field("elts"), 2)),
        parent("class-def"),
    ).has(e1.field_index.is_(1))
    if branch == 0:
        return base.has(e1.text.is_("None")).emit(n)
    return base.has(e1.qualified_name.is_(ANY_QNS)).emit(n)

def arm5():
    n = field("name", "identifier")
    return select.glob("**", path_matches = NOT_PYI).ast("function-def").has(n, field("body", not_(["pass", "return", "expr"]))).emit(n)

def arm6():
    n = field("name", "identifier")
    return select.glob("**", path_matches = NOT_PYI).ast("function-def").has(n, field("body", "expr").has(field("value", not_(["yield", "yield-from", "constant"])).first())).emit(n)

def arm7():
    n = field("name", "identifier")
    c = field("value", "constant")
    return select.glob("**", path_matches = NOT_PYI).ast("function-def").has(n, field("body", "expr").has(c.first())).has(c.text.is_(["True", "False", "None"])).emit(n)

def arm_bytes():
    n = field("name", "identifier")
    return select.glob("**", path_matches = NOT_PYI).ast("function-def").has(n, field("body", "expr").has(field("value", "constant").has(child("bytes-part")).first())).emit(n)

def arm18():
    n = field("name", "identifier")
    c = field("value", "constant")
    return select.glob("**", path_matches = NOT_PYI).ast("function-def").has(n, field("body", "expr").has(c.first())).has(c.numeric_digits.matches(r".")).emit(n)

def arm19():
    n = field("name", "identifier")
    v = field("value")
    y_expr = field("body", "expr").has(field("value", ["yield", "yield-from"]).first()).first()
    ret = field("body", "return").has(v.first())
    return select.glob("**", path_matches = NOT_PYI).ast("function-def").has(n, y_expr, ret).has(ret.start.is_(gt(y_expr.start)), v.text.is_(not_("None"))).emit(n)

QUERY = query(
    [arm_bare(0), arm_bare(1)] + [arm3(b) for b in range(4)] + [arm4(0), arm4(1)],
    unless = [arm5(), arm6(), arm7(), arm_bytes(), arm18(), arm19()],
    suppress = suppress(["PYI058"]),
)
