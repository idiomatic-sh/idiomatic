load("python/ruff/noqa-directives.star", "suppress")

INT_CALLS = [
    "builtins.int", "builtins.len", "builtins.id", "builtins.hash", "builtins.ord",
    "math.ceil", "math.floor", "math.trunc", "math.comb", "math.factorial",
    "math.gcd", "math.isqrt", "math.lcm", "math.perm",
]

def int_call(arg_branch, extra_conds = None):
    base = select.ast("call").has(
        field("func", ["name", "attribute"], qualified_name = "builtins.int"),
        child("call-arguments").has(arg_branch).no(child("starred"), child("keyword")),
    )
    return base.has(*extra_conds) if extra_conds != None else base

def arm0():
    v = child("constant")
    return int_call(v.no(before(not_("keyword"))), [v.field_index.is_(0), v.numeric_float.is_(0), v.text.is_(not_(["True", "False"])), v.text.ends_with(not_("j")), v.text.ends_with(not_("J"))])

def arm1():
    v = child("unary-op")
    op = field("operand", "constant")
    return int_call(v.has(op).no(before(not_("keyword"))), [v.field_index.is_(0), v.op.is_(["+", "-", "~"]), op.numeric_float.is_(0), op.text.is_(not_(["True", "False"]))])

def arm2():
    v = child("bin-op")
    l = field("left", "constant")
    r = field("right", "constant")
    return int_call(v.has(l, r).no(before(not_("keyword"))), [v.field_index.is_(0), v.op.is_(["+", "-", "*", "**", "//", "%", "<<", ">>", "|", "&", "^"]), l.numeric_float.is_(0), l.text.is_(not_(["True", "False"])), r.numeric_float.is_(0), r.text.is_(not_(["True", "False"]))])

def arm3():
    v = child("call")
    return int_call(v.has(field("func", ["name", "attribute"], qualified_name = INT_CALLS)).no(before(not_("keyword"))), [v.field_index.is_(0)])

def arm4():
    v = child("call")
    ra = child(not_("keyword"))
    return int_call(
        v.has(
            field("func", ["name", "attribute"], qualified_name = "builtins.round"),
            child("call-arguments").has(ra.no(before(not_("keyword")))).no(child("starred"), child("keyword")),
        ).no(before(not_("keyword"))),
        [v.field_index.is_(0), ra.field_index.is_(0)],
    )

def arm5():
    v = child("call")
    ra = child(not_("keyword"))
    nd = child("constant")
    return int_call(
        v.has(
            field("func", ["name", "attribute"], qualified_name = "builtins.round"),
            child("call-arguments").has(ra.first(), nd.no(before(not_("keyword"))).last()).no(child("starred"), child("keyword")).first(),
        ).no(before(not_("keyword"))),
        [v.field_index.is_(0), ra.field_index.is_(0), nd.field_index.is_(1), nd.text.is_("None")],
    )

def arm6():
    v = child("call")
    ra = child("constant")
    nd = child("constant")
    return int_call(
        v.has(
            field("func", ["name", "attribute"], qualified_name = "builtins.round"),
            child("call-arguments").has(ra.first(), nd.no(before(not_("keyword"))).last()).no(child("starred"), child("keyword")).first(),
        ).no(before(not_("keyword"))),
        [v.field_index.is_(0), ra.field_index.is_(0), ra.numeric_float.is_(0), ra.text.is_(not_(["True", "False"])), nd.field_index.is_(1), nd.numeric_float.is_(0), nd.text.ends_with(not_("j")), nd.text.ends_with(not_("J"))],
    )

def arm7():
    v = child("call")
    ra = child("constant")
    nd = child(["unary-op", "bin-op"])
    return int_call(
        v.has(
            field("func", ["name", "attribute"], qualified_name = "builtins.round"),
            child("call-arguments").has(ra.first(), nd.no(before(not_("keyword"))).last()).no(child("starred"), child("keyword")).first(),
        ).no(before(not_("keyword"))),
        [v.field_index.is_(0), ra.field_index.is_(0), ra.numeric_float.is_(0), ra.text.is_(not_(["True", "False"])), nd.field_index.is_(1)],
    )

def arm8():
    v = child("named-expr")
    init = field("value", "constant")
    return int_call(v.has(init.first()).no(before(not_("keyword"))), [v.field_index.is_(0), init.numeric_float.is_(0), init.text.is_(not_(["True", "False"])), init.text.ends_with(not_("j")), init.text.ends_with(not_("J"))])

def arm9():
    v = child("if-exp")
    b1 = field("body", "constant")
    b2 = field("orelse", "constant")
    return int_call(v.has(b1.first(), b2.first()).no(before(not_("keyword"))), [v.field_index.is_(0), b1.numeric_float.is_(0), b1.text.is_(not_(["True", "False"])), b1.text.ends_with(not_("j")), b2.numeric_float.is_(0), b2.text.is_(not_(["True", "False"])), b2.text.ends_with(not_("j"))])

def arm10():
    v = child("bool-op")
    return int_call(v.no(field("values", not_(["constant", "unary-op"])), field("values", "constant", numeric_float = 1), field("values", "constant", text = ["True", "False", "None"]), before(not_("keyword"))), [v.field_index.is_(0)])

def arm11():
    v = child("call")
    ra = child("name")
    nd = child("constant")
    return int_call(
        v.has(
            field("func", ["name", "attribute"], qualified_name = "builtins.round"),
            child("call-arguments").has(
                ra.has(declaration("name").has(parent("assign").has(field("value", "constant", numeric_float = 0, text = not_(["True", "False"])).first()))).first(),
                nd.no(before(not_("keyword"))).last(),
            ).no(child("starred"), child("keyword")).first(),
        ).no(before(not_("keyword"))),
        [v.field_index.is_(0), ra.field_index.is_(0), ra.binding_writes.is_(0), nd.field_index.is_(1), nd.numeric_float.is_(0), nd.text.ends_with(not_("j")), nd.text.ends_with(not_("J"))],
    )

def arm12():
    v = child("name")
    return int_call(
        v.has(declaration("name").has(parent("assign").has(field("value", "constant", numeric_float = 0, text = not_(["True", "False"])).first()))).no(before(not_("keyword"))),
        [v.field_index.is_(0), v.binding_writes.is_(0)],
    )

QUERY = query(
    [arm0(), arm1(), arm2(), arm3(), arm4(), arm5(), arm6(), arm7(), arm8(), arm9(), arm10(), arm11(), arm12()],
    suppress = suppress(["RUF046"]),
)
