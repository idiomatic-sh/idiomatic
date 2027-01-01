load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    f = field("func", ["name", "attribute"])
    return select.ast("call").has(f).no(child("call-arguments").has(child())).has(f.qualified_name.is_(["builtins.bool", "builtins.bytes", "builtins.complex", "builtins.float", "builtins.int", "builtins.str"]))

def arm1(branch):
    f = field("func", ["name", "attribute"])
    arg = child("constant")
    base = select.ast("call").has(f, child("call-arguments").has(arg.no(before())).no(child("keyword"))).has(f.qualified_name.is_(["builtins.bool", "builtins.int", "builtins.float"]), arg.field_index.is_(0))
    if branch == 0:
        return base.has(f.qualified_name.is_("builtins.bool"), arg.text.is_(["True", "False"]))
    elif branch == 1:
        return base.has(f.qualified_name.is_("builtins.int"), arg.numeric_float.is_(0), arg.text.is_(not_(["True", "False"])))
    return base.has(f.qualified_name.is_("builtins.float"), arg.numeric_float.is_(1))

def arm2():
    f = field("func", ["name", "attribute"])
    arg = child("constant")
    return select.ast("call").has(f, child("call-arguments").has(arg.has(child("number", matches = r"[jJ]$")).no(before())).no(child("keyword"))).has(arg.field_index.is_(0), f.qualified_name.is_("builtins.complex"))

def arm3(branch):
    f = field("func", ["name", "attribute"])
    arg = child("constant")
    part = "string-part" if branch == 0 else "bytes-part"
    qn = "builtins.str" if branch == 0 else "builtins.bytes"
    return select.ast("call").has(f, child("call-arguments").has(arg.has(child(part)).no(before())).no(child("keyword"))).has(f.qualified_name.is_(qn), arg.field_index.is_(0))

def arm4(branch):
    f = field("func", ["name", "attribute"])
    arg = child("unary-op")
    op = field("operand", "constant")
    base = select.ast("call").has(f, child("call-arguments").has(arg.has(op).no(before())).no(child("keyword"))).has(f.qualified_name.is_(["builtins.int", "builtins.float"]), arg.field_index.is_(0), arg.op.is_(["+", "-"]))
    if branch == 0:
        return base.has(f.qualified_name.is_("builtins.int"), op.numeric_float.is_(0), op.text.is_(not_(["True", "False"])))
    return base.has(f.qualified_name.is_("builtins.float"), op.numeric_float.is_(1))

def arm5():
    f = field("func", ["name", "attribute"])
    arg = child("unary-op")
    op = field("operand", "constant").has(child("number", matches = r"[jJ]$"))
    return select.ast("call").has(f, child("call-arguments").has(arg.has(op).no(before())).no(child("keyword"))).has(arg.field_index.is_(0), arg.op.is_(["+", "-"]), f.qualified_name.is_("builtins.complex"))

def arm6():
    f = field("func", ["name", "attribute"])
    return select.ast("call").has(
        f,
        child("call-arguments").has(child("keyword").has(field("arg", "identifier", text = "object"), field("value", "constant").has(child("string-part"))).no(before(), after())),
    ).has(f.qualified_name.is_("builtins.str"))

def arm7():
    f = field("func", ["name", "attribute"])
    c = field("value", "constant").has(child("number", matches = r"[jJ]$"))
    return select.ast("call").has(
        f,
        child("call-arguments").has(child("keyword").has(field("arg", "identifier", text = "real"), c).no(before(), after())),
    ).has(f.qualified_name.is_("builtins.complex"))

def arm8():
    f = field("func", ["name", "attribute"])
    u = field("value", "unary-op")
    op = field("operand", "constant").has(child("number", matches = r"[jJ]$"))
    return select.ast("call").has(
        f,
        child("call-arguments").has(child("keyword").has(field("arg", "identifier", text = "real"), u.has(op)).no(before(), after())),
    ).has(f.qualified_name.is_("builtins.complex"), u.op.is_(["+", "-"]))

def arm9():
    f = field("func", ["name", "attribute"])
    c = child("constant").has(child("number", matches = r"[jJ]$"))
    return select.ast("call").has(f, child("call-arguments").has(c)).has(f.qualified_name.is_("builtins.float"))

def arm10():
    f = field("func", ["name", "attribute"])
    op = field("operand", "constant").has(child("number", matches = r"[jJ]$"))
    return select.ast("call").has(f, child("call-arguments").has(child("unary-op").has(op))).has(f.qualified_name.is_("builtins.float"))

QUERY = query(
    [arm0()] + [arm1(b) for b in range(3)] + [arm2(), arm3(0), arm3(1), arm4(0), arm4(1), arm5(), arm6(), arm7(), arm8()],
    unless = [
        arm9(),
        arm10(),
        select.ast("call").has(ancestor("joined-str").has(ancestor("joined-str"))),
    ],
    suppress = suppress(["UP018"]),
)
