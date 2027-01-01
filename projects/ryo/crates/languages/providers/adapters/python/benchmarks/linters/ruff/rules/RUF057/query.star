load("python/ruff/noqa-directives.star", "suppress")

INT_CALLS = [
    "builtins.int", "builtins.len", "builtins.id", "builtins.hash", "builtins.ord",
    "math.ceil", "math.floor", "math.trunc", "math.comb", "math.factorial",
    "math.gcd", "math.isqrt", "math.lcm", "math.perm",
]

def round_pos(args_branch, extra_conds, no_kw = True):
    ca = child("call-arguments").has(*args_branch).no(child("starred"), child("keyword")) if no_kw else child("call-arguments").has(*args_branch).no(child("starred"))
    return select.ast("call").has(
        field("func", ["name", "attribute"], qualified_name = "builtins.round"),
        ca,
    ).has(*extra_conds)

def nd_cond(base, nd, branch):
    if branch == 0:
        return base.has(nd.text.is_("None"))
    return base.has(nd.numeric_float.is_(0), nd.numeric_value.is_(ge(0)), nd.text.is_(not_(["True", "False"])))

def arm0():
    v = child("constant")
    return round_pos([v.no(before(not_("keyword")))], [v.field_index.is_(0), v.numeric_float.is_(0), v.text.is_(not_(["True", "False"]))])

def arm1(branch):
    v = child("constant")
    nd = child("constant")
    return nd_cond(round_pos([v.first(), nd.no(before(not_("keyword"))).last()], [v.field_index.is_(0), v.numeric_float.is_(0), v.text.is_(not_(["True", "False"])), nd.field_index.is_(1)]), nd, branch)

def arm2():
    v = child("unary-op")
    op = field("operand", "constant")
    return round_pos([v.has(op).no(before(not_("keyword")))], [v.field_index.is_(0), v.op.is_(["+", "-", "~"]), op.numeric_float.is_(0), op.text.is_(not_(["True", "False"]))])

def arm3():
    v = child("bin-op")
    l = field("left", "constant")
    r = field("right", "constant")
    return round_pos([v.has(l, r).no(before(not_("keyword")))], [v.field_index.is_(0), v.op.is_(["+", "-", "*", "//", "%", "<<", ">>", "|", "&", "^"]), l.numeric_float.is_(0), l.text.is_(not_(["True", "False"])), r.numeric_float.is_(0), r.text.is_(not_(["True", "False"]))])

def arm4(branch):
    v = child("bin-op")
    l = field("left", "constant")
    r = field("right", "constant")
    nd = child("constant")
    return nd_cond(round_pos([v.has(l, r).first(), nd.no(before(not_("keyword"))).last()], [v.field_index.is_(0), v.op.is_(["+", "-", "*", "//", "%", "<<", ">>", "|", "&", "^"]), l.numeric_float.is_(0), l.text.is_(not_(["True", "False"])), r.numeric_float.is_(0), r.text.is_(not_(["True", "False"])), nd.field_index.is_(1)]), nd, branch)

def arm5():
    v = child("call")
    return round_pos([v.has(field("func", ["name", "attribute"], qualified_name = INT_CALLS)).no(before(not_("keyword")))], [v.field_index.is_(0)])

def arm6():
    v = child("name")
    return round_pos([v.has(declaration("name").has(parent("assign").has(field("value", "constant", numeric_float = 0, text = not_(["True", "False"]))))).no(before(not_("keyword")))], [v.field_index.is_(0), v.binding_writes.is_(0)])

def arm7(branch):
    v = child("name")
    nd = child("constant")
    return nd_cond(round_pos([v.has(declaration("name").has(parent("assign").has(field("value", "constant", numeric_float = 0, text = not_(["True", "False"]))))).first(), nd.no(before(not_("keyword"))).last()], [v.field_index.is_(0), v.binding_writes.is_(0), nd.field_index.is_(1)]), nd, branch)

def arm8():
    v = child("name")
    return round_pos([v.has(declaration("name").has(parent("ann-assign").has(field("annotation", ["name", "attribute"], qualified_name = "builtins.int")))).no(before(not_("keyword")))], [v.field_index.is_(0), v.binding_writes.is_(0)])

def arm9():
    v = child("name")
    return round_pos([v.has(declaration("arg").has(field("annotation", ["name", "attribute"], qualified_name = "builtins.int"))).no(before(not_("keyword")))], [v.field_index.is_(0)])

def arm_kw_only():
    return select.ast("call").has(
        field("func", ["name", "attribute"], qualified_name = "builtins.round"),
        child("call-arguments").has(
            child("keyword").has(field("arg", "identifier", text = "number"), field("value", "constant", numeric_float = 0, text = not_(["True", "False"]))),
        ).no(child("starred"), child("keyword").has(field("arg", "identifier", text = not_("number")))),
    )

def arm10(branch):
    v = child("constant")
    nd = field("value", "constant")
    return nd_cond(round_pos([v.first(), child("keyword").has(field("arg", "identifier", text = "ndigits"), nd).first()], [v.field_index.is_(0), v.numeric_float.is_(0), v.text.is_(not_(["True", "False"]))], no_kw = False), nd, branch)

def arm11(branch):
    nd = field("value", "constant")
    return nd_cond(
        select.ast("call").has(
            field("func", ["name", "attribute"], qualified_name = "builtins.round"),
            child("call-arguments").has(
                child("keyword").has(field("arg", "identifier", text = "number"), field("value", "constant", numeric_float = 0, text = not_(["True", "False"]))).first(),
                child("keyword").has(field("arg", "identifier", text = "ndigits"), nd).first(),
            ).no(child("starred")),
        ),
        nd,
        branch,
    )

QUERY = query(
    [arm0(), arm1(0), arm1(1), arm2(), arm3(), arm4(0), arm4(1), arm5(), arm6(), arm7(0), arm7(1), arm8(), arm9(), arm_kw_only(), arm10(0), arm10(1), arm11(0), arm11(1)],
    suppress = suppress(["RUF057"]),
)
