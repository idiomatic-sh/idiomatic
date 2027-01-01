load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    outer = select.ast("if")
    kw = child("name-token", text = "if")
    itest = field("test")
    col = child("colon")
    b0 = field("body")
    return outer.has(kw.first(), field("body", "if").has(itest, col.first(), b0.first()).no(field("orelse"), field("body", "if").no(field("orelse")))).no(field("orelse"), field("test", "constant", text = ["True", "False"]), field("test", "name", text = "TYPE_CHECKING"), field("test", "attribute").has(field("attr", "identifier", text = "TYPE_CHECKING")), field("test", "compare").has(field("left", "name", text = "__name__"), field("comparators", "constant").has(child("string-part"))).count(field("comparators"), 1)).count(field("body"), 1).has(kw.start.is_(outer.start), b0.field_index.is_(0), col.start.is_(ge(itest.end)), col.end.is_(le(b0.start))).emit(kw).span(kw, col)

def arm1():
    outer = select.ast("if")
    kw = child("name-token", text = "if")
    itest = field("test")
    col = child("colon")
    b0 = field("body")
    return outer.has(kw.first(), field("body", "if").has(field("body", "if").has(itest, col.first(), b0.first()).no(field("orelse"), field("body", "if").no(field("orelse")))).no(field("orelse")).count(field("body"), 1)).no(field("orelse"), field("test", "constant", text = ["True", "False"]), field("test", "name", text = "TYPE_CHECKING"), field("test", "attribute").has(field("attr", "identifier", text = "TYPE_CHECKING")), field("test", "compare").has(field("left", "name", text = "__name__"), field("comparators", "constant").has(child("string-part"))).count(field("comparators"), 1)).count(field("body"), 1).has(kw.start.is_(outer.start), b0.field_index.is_(0), col.start.is_(ge(itest.end)), col.end.is_(le(b0.start))).emit(kw).span(kw, col)

def arm2():
    e = field("orelse", "elif-else-clause", starts_with = "elif")
    ekw = child("name-token", text = "elif")
    inner = field("body", "if")
    itest = field("test")
    col = child("colon")
    b0 = field("body")
    return select.ast("if").has(e.has(ekw.first(), inner.has(itest, col.first(), b0.first()).no(field("orelse"), before())).no(before("elif-else-clause"))).count(field("body"), 1).has(ekw.start.is_(e.start), inner.field_index.is_(0), b0.field_index.is_(0), col.start.is_(ge(itest.end)), col.end.is_(le(b0.start))).emit(ekw).span(ekw, col)

def arm3():
    outer = select.ast("if")
    kw = child("name-token", text = "if")
    itest = field("test")
    col = child("colon")
    b0 = field("body")
    return outer.has(kw.first(), field("test").has(contains(["attribute", "name"], qualified_name = ["sys.version_info", "sys.platform", "typing.TYPE_CHECKING", "typing_extensions.TYPE_CHECKING"])), field("body", "if").has(itest, col.first(), b0.first())).has(kw.start.is_(outer.start), b0.field_index.is_(0), col.start.is_(ge(itest.end)), col.end.is_(le(b0.start))).emit(kw).span(kw, col)

def arm4():
    outer = select.ast("if")
    kw = child("name-token", text = "if")
    itest = field("test")
    col = child("colon")
    b0 = field("body")
    return outer.has(kw.first(), field("test", ["attribute", "name"], qualified_name = ["sys.version_info", "sys.platform", "typing.TYPE_CHECKING", "typing_extensions.TYPE_CHECKING"]), field("body", "if").has(itest, col.first(), b0.first())).has(kw.start.is_(outer.start), b0.field_index.is_(0), col.start.is_(ge(itest.end)), col.end.is_(le(b0.start))).emit(kw).span(kw, col)

def arm5():
    outer = select.ast("if")
    kw = child("name-token", text = "if")
    itest = field("test")
    col = child("colon")
    b0 = field("body")
    return outer.has(kw.first(), field("test").has(contains(["attribute", "name"], qualified_name = ["sys.version_info", "sys.platform", "typing.TYPE_CHECKING", "typing_extensions.TYPE_CHECKING"])), field("body", "if").has(field("body", "if").has(itest, col.first(), b0.first()))).has(kw.start.is_(outer.start), b0.field_index.is_(0), col.start.is_(ge(itest.end)), col.end.is_(le(b0.start))).emit(kw).span(kw, col)

def arm6():
    outer = select.ast("if")
    kw = child("name-token", text = "if")
    itest = field("test")
    col = child("colon")
    b0 = field("body")
    return outer.has(kw.first(), field("test", ["attribute", "name"], qualified_name = ["sys.version_info", "sys.platform", "typing.TYPE_CHECKING", "typing_extensions.TYPE_CHECKING"]), field("body", "if").has(field("body", "if").has(itest, col.first(), b0.first()))).has(kw.start.is_(outer.start), b0.field_index.is_(0), col.start.is_(ge(itest.end)), col.end.is_(le(b0.start))).emit(kw).span(kw, col)

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
    ],
    unless = [
        arm3(),
        arm4(),
        arm5(),
        arm6(),
    ],
    suppress = suppress(["SIM102"]),
)
