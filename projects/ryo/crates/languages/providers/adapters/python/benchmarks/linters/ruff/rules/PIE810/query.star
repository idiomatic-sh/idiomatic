load("python/ruff/noqa-directives.star", "suppress")

METHODS = ["startswith", "endswith"]

def one_pos_arg():
    return child("call-arguments").has(child(not_("keyword")).no(before(not_("keyword")), after(not_("keyword")))).no(child("keyword"))

def arm0():
    b = select.ast("bool-op")
    c1 = field("values", "call")
    r1 = field("value", "name")
    a1 = field("attr", "identifier", text = METHODS)
    c2 = field("values", "call", start = gt(c1.start))
    return b.has(
        child("name-token", text = "or"),
        c1.has(field("func", "attribute").has(r1, a1), one_pos_arg()),
        c2.has(
            field("func", "attribute").has(field("value", "name", static_name = r1.static_name), field("attr", "identifier", text = a1.text)),
            one_pos_arg(),
        ).first(),
    ).keyed(c1)

def arm1():
    b = select.ast("bool-op")
    c1 = field("values", "call")
    r1 = field("value", "name")
    a1 = field("attr", "identifier", text = METHODS)
    c0 = field("values", "call", start = lt(c1.start))
    return b.has(
        child("name-token", text = "or"),
        c1.has(field("func", "attribute").has(r1, a1)),
        c0.has(
            field("func", "attribute").has(field("value", "name", static_name = r1.static_name), field("attr", "identifier", text = a1.text)),
            child("call-arguments").has(child(not_("keyword")).no(after(not_("keyword")))).no(child("keyword")),
        ).first(),
    ).keyed(c1)

def arm2():
    b = select.ast("bool-op")
    c1 = field("values", "call")
    extra = child(not_("keyword"))
    return b.has(c1.has(child("call-arguments").has(extra))).has(extra.field_index.is_(1)).keyed(c1)

def arm_tuple_arg(decl_branch):
    b = select.ast("bool-op")
    c1 = field("values", "call")
    arg = child("name")
    return b.has(c1.has(child("call-arguments").has(arg.has(decl_branch)))).has(arg.field_index.is_(0)).keyed(c1)

def arm6():
    b = select.ast("bool-op")
    c1 = field("values", "call")
    arg = child("name")
    p = declaration("arg")
    p2 = field("vararg", "arg")
    return b.has(c1.has(child("call-arguments").has(arg.has(p.has(parent("arguments").has(p2)))))).has(arg.field_index.is_(0), p.start.is_(p2.start)).keyed(c1)

QUERY = query(
    arm0(),
    unless = [
        arm1(),
        arm2(),
        arm_tuple_arg(declaration("name").has(parent("assign").has(field("value", "tuple")))),
        arm_tuple_arg(declaration("name").has(parent("assign").has(field("value", "call").has(field("func", ["name", "attribute"], qualified_name = "builtins.tuple"))))),
        arm_tuple_arg(declaration("name").has(parent("ann-assign").has(field("annotation", "subscript").has(field("value", ["name", "attribute"], qualified_name = ["builtins.tuple", "typing.Tuple"]))))),
        arm6(),
    ],
    suppress = suppress(["PIE810"]),
)
