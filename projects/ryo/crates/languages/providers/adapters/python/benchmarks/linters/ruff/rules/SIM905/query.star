load("python/ruff/noqa-directives.star", "suppress")

def no_maxsplit_kw(arg_branch):
    return child("call-arguments").has(arg_branch.count(after(not_("keyword")), 1)).no(child("keyword").has(field("arg", "identifier", text = "maxsplit")))

def arm0():
    f = field("func", "attribute")
    s = field("value", "constant")
    return select.ast("call").has(f.has(s)).no(
        child("call-arguments").has(child("starred")),
        child("call-arguments").has(child("keyword", static_name = not_(["sep", "maxsplit"]))),
        child("call-arguments").has(child("keyword").no(field("arg", "identifier"))),
        child("call-arguments").has(child(not_("keyword")).count(after(not_("keyword")), gt(1))),
        child("call-arguments").has(child(not_(["keyword", "constant"])).no(after(not_("keyword")))),
        child("call-arguments").has(child("constant", text = ["True", "False", "..."]).no(after(not_("keyword")))),
        child("call-arguments").has(child("keyword", static_name = "sep").has(field("value", not_("constant")))),
        child("call-arguments").has(child("keyword", static_name = "sep").has(field("value", "constant", text = ["True", "False", "..."]))),
        no_maxsplit_kw(child(not_(["keyword", "constant", "unary-op"]))),
        no_maxsplit_kw(child("constant", numeric_value = gt(2147483647))),
        no_maxsplit_kw(child("constant", text = ["True", "False", "None", "..."])),
        no_maxsplit_kw(child("constant", numeric_float = 1)),
        no_maxsplit_kw(child("unary-op", op = not_("-"))),
        no_maxsplit_kw(child("unary-op").has(field("operand", not_("constant")))),
        no_maxsplit_kw(child("unary-op").has(field("operand", "constant", numeric_value = gt(2147483647)))),
        child("call-arguments").has(child("keyword", static_name = "maxsplit").has(field("value", not_(["constant", "unary-op"])))),
        child("call-arguments").has(child("keyword", static_name = "maxsplit").has(field("value", "constant", numeric_value = gt(2147483647)))),
        child("call-arguments").has(child("keyword", static_name = "maxsplit").has(field("value", "constant", text = ["True", "False", "None", "..."]))),
        child("call-arguments").has(child("keyword", static_name = "maxsplit").has(field("value", "constant", numeric_float = 1))),
        child("call-arguments").has(child("keyword", static_name = "maxsplit").has(field("value", "unary-op", op = not_("-")))),
        child("call-arguments").has(child("keyword", static_name = "maxsplit").has(field("value", "unary-op").has(field("operand", not_("constant"))))),
        child("call-arguments").has(child("keyword", static_name = "maxsplit").has(field("value", "unary-op").has(field("operand", "constant", numeric_value = gt(2147483647))))),
    ).has(f.static_name.is_(["split", "rsplit"]), s.string_decoded.is_(s.string_decoded))

def arm1():
    f = field("func", "attribute")
    v = child("constant")
    return select.ast("call").has(f.has(field("value", "constant")), child("call-arguments").has(v.no(after(not_("keyword"))))).has(f.static_name.is_(["split", "rsplit"]), v.numeric_digits.matches(r"."))

def arm2():
    f = field("func", "attribute")
    kw = child("keyword")
    v = field("value", "constant")
    return select.ast("call").has(f.has(field("value", "constant")), child("call-arguments").has(kw.has(v))).has(f.static_name.is_(["split", "rsplit"]), kw.static_name.is_("sep"), v.numeric_digits.matches(r"."))

def arm3():
    f = field("func", "attribute")
    v = child("constant")
    return select.ast("call").has(
        f.has(field("value", "constant")),
        child("call-arguments").has(v.count(after(not_("keyword")), 1)).no(child("keyword").has(field("arg", "identifier", text = "maxsplit"))),
    ).has(f.static_name.is_(["split", "rsplit"]), v.string_decoded.is_(v.string_decoded))

def arm4():
    f = field("func", "attribute")
    kw = child("keyword")
    v = field("value", "constant")
    return select.ast("call").has(f.has(field("value", "constant")), child("call-arguments").has(kw.has(v))).has(f.static_name.is_(["split", "rsplit"]), kw.static_name.is_("maxsplit"), v.string_decoded.is_(v.string_decoded))

QUERY = query(
    arm0(),
    unless = [arm1(), arm2(), arm3(), arm4()],
    suppress = suppress(["SIM905"]),
)
