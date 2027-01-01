load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    c = field("iter", "call")
    f = field("func", ["name", "attribute"])
    arg = contains(["list", "tuple", "set"], outside = "call")
    return select.ast(["for", "async-for"]).has(c.has(f, arg.has(parent("call-arguments")).no(after(not_("keyword"))))).has(f.qualified_name.is_("builtins.list"), arg.field_index.is_(0)).emit(c)

def arm1():
    lp = select.ast(["for", "async-for"])
    c = field("iter", "call")
    arg = contains("name", outside = "call")
    lhs = declaration("name")
    return lp.has(c.has(field("func", ["name", "attribute"], qualified_name = "builtins.list"), arg.has(parent("call-arguments"), lhs.has(parent("assign").has(field("value", ["list", "tuple", "set"])))).no(after(not_("keyword"))))).has(arg.field_index.is_(0), lhs.start.is_(lt(lp.start))).emit(c)

def arm2():
    lp = select.ast(["for", "async-for"])
    c = field("iter", "call")
    arg = contains("name", outside = "call")
    lhs = declaration("name")
    return lp.has(c.has(field("func", ["name", "attribute"], qualified_name = "builtins.list"), arg.has(parent("call-arguments"), lhs.has(parent("ann-assign").has(field("value", ["list", "tuple", "set"])))).no(after(not_("keyword"))))).has(arg.field_index.is_(0), lhs.start.is_(lt(lp.start))).emit(c)

def arm3():
    c = field("iter", "call")
    arg = contains("name", outside = "call")
    return select.ast(["for", "async-for"]).has(c.has(field("func", ["name", "attribute"], qualified_name = "builtins.list"), arg.has(parent("call-arguments"))), field("body").has(contains("expr").has(field("value", "call").has(field("func", "attribute").has(field("value", "name", static_name = arg.static_name), field("attr", "identifier", text = ["append", "insert", "extend", "remove", "pop", "clear", "reverse", "sort"])))))).has(arg.field_index.is_(0)).emit(c)

def arm4():
    c = field("iter", "call")
    arg = contains("name", outside = "call")
    return select.ast(["for", "async-for"]).has(c.has(field("func", ["name", "attribute"], qualified_name = "builtins.list"), arg.has(parent("call-arguments"))), field("body", "expr").has(field("value", "call").has(field("func", "attribute").has(field("value", "name", static_name = arg.static_name), field("attr", "identifier", text = ["append", "insert", "extend", "remove", "pop", "clear", "reverse", "sort"]))))).has(arg.field_index.is_(0)).emit(c)

def arm5():
    c = field("iter", "call")
    arg = contains("name", outside = "call")
    return select.ast(["for", "async-for"]).has(c.has(field("func", ["name", "attribute"], qualified_name = "builtins.list"), arg.has(parent("call-arguments"))), field("body").has(contains("aug-assign").has(field("target", "name", static_name = arg.static_name)))).has(arg.field_index.is_(0)).emit(c)

def arm6():
    c = field("iter", "call")
    arg = contains("name", outside = "call")
    return select.ast(["for", "async-for"]).has(c.has(field("func", ["name", "attribute"], qualified_name = "builtins.list"), arg.has(parent("call-arguments"))), field("body", "aug-assign").has(field("target", "name", static_name = arg.static_name))).has(arg.field_index.is_(0)).emit(c)

def arm7():
    lp = select.ast(["for", "async-for"])
    c = field("iter", "call")
    arg = contains("name", outside = "call")
    lhs = declaration("name")
    return lp.has(c.has(field("func", ["name", "attribute"], qualified_name = "builtins.list"), arg.has(parent("call-arguments"), lhs.has(parent("named-expr").has(field("value", ["list", "tuple", "set"])))).no(after(not_("keyword"))))).has(arg.field_index.is_(0), lhs.start.is_(lt(lp.start))).emit(c)

def arm8():
    lp = select.ast(["for", "async-for"])
    c = field("iter", "call")
    arg = contains("name", outside = "call")
    lhs = declaration("name")
    lv = field("elts", ["list", "tuple", "set"])
    return lp.has(c.has(field("func", ["name", "attribute"], qualified_name = "builtins.list"), arg.has(parent("call-arguments"), lhs.has(parent(["tuple", "list"]).has(parent("assign").has(field("value", ["tuple", "list", "set"]).has(lv))))).no(after(not_("keyword"))))).has(arg.field_index.is_(0), lhs.field_index.is_(lv.field_index), lhs.start.is_(lt(lp.start))).emit(c)

def arm9():
    lp = select.ast(["for", "async-for"])
    c = field("iter", "call")
    arg = contains("name", outside = "call")
    lhs = declaration("name")
    inner_t = parent(["tuple", "list"])
    inner_v = field("elts", ["tuple", "list"])
    lv = field("elts", ["list", "tuple", "set"])
    return lp.has(c.has(field("func", ["name", "attribute"], qualified_name = "builtins.list"), arg.has(parent("call-arguments"), lhs.has(inner_t.has(parent(["tuple", "list"]).has(parent("assign").has(field("value", ["tuple", "list"]).has(inner_v.has(lv))))))).no(after(not_("keyword"))))).has(arg.field_index.is_(0), inner_t.field_index.is_(inner_v.field_index), lhs.field_index.is_(lv.field_index), lhs.start.is_(lt(lp.start))).emit(c)

def arm10():
    c = field("iter", "call")
    arg = contains("name", outside = "call")
    return select.ast(["for", "async-for"]).has(c.has(field("func", ["name", "attribute"], qualified_name = "builtins.list"), arg.has(parent("call-arguments"))), contains(["assign", "delete"]).has(field("targets", "subscript").has(field("value", "name", static_name = arg.static_name)))).has(arg.field_index.is_(0)).emit(c)

def arm11():
    c = field("iter", "call")
    arg = contains("name", outside = "call")
    return select.ast(["for", "async-for"]).has(c.has(field("func", ["name", "attribute"], qualified_name = "builtins.list"), arg.has(parent("call-arguments"))), contains("ann-assign").has(field("target", "subscript").has(field("value", "name", static_name = arg.static_name)))).has(arg.field_index.is_(0)).emit(c)

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
        arm7(),
        arm8(),
        arm9(),
    ],
    unless = [
        arm3(),
        arm4(),
        arm5(),
        arm6(),
        arm10(),
        arm11(),
    ],
    suppress = suppress(["PERF101"]),
)
