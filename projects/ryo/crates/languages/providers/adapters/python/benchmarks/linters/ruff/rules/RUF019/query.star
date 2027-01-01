load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    cmp = field("values", "compare")
    k = field("left")
    d = field("comparators")
    sub = field("values", "subscript")
    d2 = field("value")
    k2 = field("slice")
    return select.ast("bool-op").has(child("name-token", text = "and"), cmp.has(child("name-token", text = "in"), k, d).no(child("name-token", text = "not")).count(field("comparators"), 1).first(), sub.has(d2, k2).last()).count(field("values"), 2).has(cmp.field_index.is_(0), sub.field_index.is_(1), k.expression_key.is_(k2.expression_key), d.expression_key.is_(d2.expression_key), k.expression_pure.is_(1), d.expression_pure.is_(1))

def arm1():
    cmp = field("values", "compare")
    k = field("left", "call")
    kf = field("func", "name")
    d = field("comparators")
    sub = field("values", "subscript")
    d2 = field("value")
    k2 = field("slice")
    return select.ast("bool-op").has(child("name-token", text = "and"), cmp.has(child("name-token", text = "in"), k.has(kf).no(child("call-arguments").has(child())), d).no(child("name-token", text = "not")).count(field("comparators"), 1).first(), sub.has(d2, k2).last()).count(field("values"), 2).has(cmp.field_index.is_(0), sub.field_index.is_(1), kf.qualified_name.is_(["builtins.list", "builtins.dict", "builtins.set", "builtins.tuple", "builtins.frozenset"]), kf.binding_state.is_("builtin"), k.expression_key.is_(k2.expression_key), d.expression_key.is_(d2.expression_key), d.expression_pure.is_(1))

def arm2():
    b = field("body", "bool-op")
    return select.ast(["if", "while", "assert", "if-exp"]).has(b).emit(b)

def arm3():
    b = field("orelse", "bool-op")
    return select.ast("if-exp").has(b).emit(b)

def arm_comp_iter():
    b = field("iter", "bool-op")
    return select.ast("comprehension").has(b).emit(b)

def arm4():
    f = field("func", ["name", "attribute"])
    b = child("bool-op")
    return select.ast("call").has(f, child("call-arguments").has(b.no(after()))).has(f.static_name.is_(not_("bool"))).emit(b)

def arm5():
    f = field("func", ["name", "attribute"])
    b = child("bool-op")
    return select.ast("call").has(f, child("call-arguments").has(b.no(after()))).has(f.static_name.is_("bool"), f.binding_state.is_(not_("builtin"))).emit(b)

QUERY = query(
    [arm0(), arm1()],
    unless = [
        select.ast("bool-op").has(field("values", "compare").has(field("comparators", "bin-op").has(field("left", not_(["constant", "joined-str", "list", "tuple", "set", "dict"]))))),
        select.ast("bool-op").has(field("values", "compare").has(field("comparators", "bin-op").has(field("right", not_(["constant", "joined-str", "list", "tuple", "set", "dict"]))))),
        select.ast("bool-op").has(field("values", "compare").has(field("left", "bin-op").has(field("left", not_(["constant", "joined-str", "list", "tuple", "set", "dict"]))))),
        select.ast("bool-op").has(field("values", "compare").has(field("left", "bin-op").has(field("right", not_(["constant", "joined-str", "list", "tuple", "set", "dict"]))))),
        select.ast("bool-op").has(field("values", "compare").has(field("left", "lambda").has(field("args", "arguments").has(contains("subscript"))))),
        select.ast("bool-op").no(
            parent(["if", "while", "assert", "if-exp"]).has(field("test")),
            parent("elif-else-clause"),
            parent("match-case").has(field("guard")),
            parent("comprehension"),
            parent("unary-op", tag = "name-token"),
            parent("bool-op"),
            parent("call-arguments").has(parent("call").has(field("func", ["name", "attribute"]))),
        ),
        arm2(),
        arm3(),
        arm_comp_iter(),
        arm4(),
        arm5(),
        select.ast("bool-op").has(after().first(), parent("call-arguments")),
        select.ast("bool-op").has(parent("bool-op").no(ancestor(["if", "while", "assert", "if-exp", "match-case", "comprehension", "unary-op", "call"]))),
    ],
    suppress = suppress(["RUF019"]),
)
