load("python/ruff/noqa-directives.star", "suppress")

def arm0(branch):
    f1 = field("func", ["name", "attribute"])
    c2 = child("call")
    f2 = field("func", ["name", "attribute"])
    base = select.ast("call").has(f1, child("call-arguments").has(c2.has(f2))).has(c2.field_index.is_(0), f1.qualified_name.is_(["builtins.set", "builtins.sorted", "builtins.list", "builtins.tuple"]))
    if branch == 0:
        return base.has(f1.qualified_name.is_(["builtins.set", "builtins.sorted"]), f2.qualified_name.is_(["builtins.list", "builtins.tuple", "builtins.reversed"]))
    elif branch == 1:
        return base.has(f1.qualified_name.is_("builtins.set"), f2.qualified_name.is_(["builtins.set", "builtins.sorted"]))
    else:
        return base.has(f1.qualified_name.is_(["builtins.list", "builtins.tuple"]), f2.qualified_name.is_(["builtins.list", "builtins.tuple"]))

def arm1():
    f1 = field("func", ["name", "attribute"])
    c2 = child("call")
    f2 = field("func", ["name", "attribute"])
    return select.ast("call").has(f1, child("call-arguments").has(c2.has(f2).no(child("call-arguments").has(child("keyword")))).no(child("keyword"))).has(c2.field_index.is_(0), f1.qualified_name.is_("builtins.sorted"), f2.qualified_name.is_("builtins.sorted"))

def arm2():
    f1 = field("func", ["name", "attribute"])
    c2 = child("call")
    f2 = field("func", ["name", "attribute"])
    a2 = field("arg", "identifier")
    v2 = field("value")
    a1 = field("arg", "identifier")
    v1 = field("value")
    return select.ast("call").has(f1, child("call-arguments").has(c2.has(f2, child("call-arguments").has(child("keyword").has(a2, v2)).first()).first(), child("keyword").has(a1, v1)).first()).has(c2.field_index.is_(0), f1.qualified_name.is_("builtins.sorted"), f2.qualified_name.is_("builtins.sorted"), a1.text.is_(a2.text), v1.expression_key.is_(v2.expression_key))

def arm3():
    f1 = field("func", ["name", "attribute"])
    c2 = child("call")
    f2 = field("func", ["name", "attribute"])
    a2 = field("arg", "identifier")
    v2 = field("value")
    a1 = field("arg", "identifier")
    v1 = field("value")
    return select.ast("call").has(f1, child("call-arguments").has(c2.has(f2, child("call-arguments").has(child("keyword").has(a2, v2)).first()).first(), child("keyword").has(a1, v1)).first()).has(c2.field_index.is_(0), f1.qualified_name.is_("builtins.sorted"), f2.qualified_name.is_("builtins.sorted"), a1.text.is_(a2.text), v1.expression_key.is_(not_(v2.expression_key)))

def arm4():
    f1 = field("func", ["name", "attribute"])
    c2 = child("call")
    f2 = field("func", ["name", "attribute"])
    return select.ast("call").has(f1, child("call-arguments").has(c2.has(f2, child("call-arguments").has(child("keyword").has(field("arg", "identifier", text = "key"))).first()).first()).no(child("keyword").has(field("arg", "identifier", text = "key"))).first()).has(c2.field_index.is_(0), f1.qualified_name.is_("builtins.sorted"), f2.qualified_name.is_("builtins.sorted"))

def arm5():
    f1 = field("func", ["name", "attribute"])
    c2 = child("call")
    f2 = field("func", ["name", "attribute"])
    return select.ast("call").has(f1, child("call-arguments").has(child("keyword").has(field("arg", "identifier", text = "key")), c2.has(f2, child("call-arguments").no(child("keyword").has(field("arg", "identifier", text = "key"))).first()).first()).first()).has(c2.field_index.is_(0), f1.qualified_name.is_("builtins.sorted"), f2.qualified_name.is_("builtins.sorted"))

def arm6():
    f1 = field("func", ["name", "attribute"])
    c2 = child("call")
    f2 = field("func", ["name", "attribute"])
    return select.ast("call").has(f1, child("call-arguments").has(c2.has(f2, child("call-arguments").has(child("keyword").has(field("arg", "identifier", text = "reverse"))).first()).first()).no(child("keyword").has(field("arg", "identifier", text = "reverse"))).first()).has(c2.field_index.is_(0), f1.qualified_name.is_("builtins.sorted"), f2.qualified_name.is_("builtins.sorted"))

def arm7():
    f1 = field("func", ["name", "attribute"])
    c2 = child("call")
    f2 = field("func", ["name", "attribute"])
    return select.ast("call").has(f1, child("call-arguments").has(child("keyword").has(field("arg", "identifier", text = "reverse")), c2.has(f2, child("call-arguments").no(child("keyword").has(field("arg", "identifier", text = "reverse"))).first()).first()).first()).has(c2.field_index.is_(0), f1.qualified_name.is_("builtins.sorted"), f2.qualified_name.is_("builtins.sorted"))

QUERY = query(
    [arm0(branch) for branch in range(3)] + [arm1(), arm2()],
    unless = [
        arm3(),
        arm4(),
        arm5(),
        arm6(),
        arm7(),
    ],
    suppress = suppress(["C414"]),
)
