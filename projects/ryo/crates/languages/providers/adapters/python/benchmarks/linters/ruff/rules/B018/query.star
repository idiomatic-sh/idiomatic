load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    v = field("value", "attribute")
    return select.glob("**", path_matches = not_(r"\.ipynb$")).ast("expr").has(v).emit(v)

def arm1():
    v = field("value", ["name", "bin-op", "bool-op", "dict", "if-exp", "lambda", "list", "set", "slice", "starred", "tuple", "unary-op"])
    return select.glob("**", path_matches = not_(r"\.ipynb$")).ast("expr").has(v).emit(v)

def arm2():
    v = field("value", "constant")
    return select.glob("**", path_matches = not_(r"\.ipynb$")).ast("expr").has(v.no(child("string-part"))).has(v.text.is_(not_("..."))).emit(v)

def arm3():
    v = field("value", "call")
    f = field("func", "name")
    return select.glob("**", path_matches = not_(r"\.ipynb$")).ast("expr").has(v.has(f).no(child("call-arguments").has(child()))).has(f.qualified_name.is_(["builtins.list", "builtins.tuple", "builtins.set", "builtins.dict", "builtins.frozenset"]), f.binding_state.is_("builtin")).emit(v)

def arm4():
    v = field("value", not_("attribute"))
    return select.ast("expr").has(v.has(contains(["named-expr", "await", "dict-comp", "generator-exp", "list-comp", "set-comp", "subscript", "yield", "yield-from"], outside = "lambda"))).emit(v)

def arm5():
    v = field("value", not_("attribute"))
    return select.ast("expr").has(v.has(contains("call", outside = "lambda").has(child("call-arguments").has(child())))).emit(v)

def arm6():
    v = field("value", not_("attribute"))
    return select.ast("expr").has(v.has(contains("call", outside = "lambda").has(field("func", not_("name"))))).emit(v)

def arm7():
    v = field("value", not_("attribute"))
    f = field("func", "name")
    return select.ast("expr").has(v.has(contains("call", outside = "lambda").has(f))).has(f.static_name.is_(not_(["list", "tuple", "set", "dict", "frozenset"]))).emit(v)

def arm8():
    v = field("value", not_("attribute"))
    f = field("func", "name")
    return select.ast("expr").has(v.has(contains("call", outside = "lambda").has(f))).has(f.static_name.is_(["list", "tuple", "set", "dict", "frozenset"]), f.binding_state.is_(not_("builtin"))).emit(v)

def arm9(branch):
    v = field("value", not_("attribute"))
    f = field("func", "name")
    sh_s = parent(["assign", "delete"])
    base = select.ast("expr").has(v.has(contains("call").has(ancestor("lambda"), f.has(shadowed("name").has(sh_s))))).has(f.static_name.is_(["list", "tuple", "set", "dict", "frozenset"]))
    if branch == 0:
        return base.has(sh_s.start.is_(lt(v.start))).emit(v)
    else:
        return base.has(sh_s.scope_id.is_(0), v.scope_id.is_(gt(0))).emit(v)

def arm10(branch):
    v = field("value", not_("attribute"))
    f = field("func", "name")
    sh_s = parent(["assign", "delete"])
    base = select.ast("expr").has(v.has(contains("call").has(ancestor("lambda"), f.has(declaration("name").has(sh_s))))).has(f.static_name.is_(["list", "tuple", "set", "dict", "frozenset"]))
    if branch == 0:
        return base.has(sh_s.start.is_(lt(v.start))).emit(v)
    else:
        return base.has(sh_s.scope_id.is_(0), v.scope_id.is_(gt(0))).emit(v)

def arm11():
    v = field("value", "bin-op")
    return select.ast("expr").has(v.has(field("left", not_(["constant", "joined-str", "list", "tuple", "set", "dict", "list-comp", "set-comp", "dict-comp"])))).emit(v)

def arm12():
    v = field("value", "bin-op")
    return select.ast("expr").has(v.has(field("right", not_(["constant", "joined-str", "list", "tuple", "set", "dict", "list-comp", "set-comp", "dict-comp"])))).emit(v)

def arm13():
    v = field("value", not_("attribute"))
    return select.ast("expr").has(v.has(contains("bin-op", outside = "lambda").has(field("left", not_(["constant", "joined-str", "list", "tuple", "set", "dict", "list-comp", "set-comp", "dict-comp"]))))).emit(v)

def arm14():
    v = field("value", not_("attribute"))
    return select.ast("expr").has(v.has(contains("bin-op", outside = "lambda").has(field("right", not_(["constant", "joined-str", "list", "tuple", "set", "dict", "list-comp", "set-comp", "dict-comp"]))))).emit(v)

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
        arm3(),
    ],
    unless = [arm4(), arm5(), arm6(), arm7(), arm8()] + [arm9(branch) for branch in range(2)] + [arm10(branch) for branch in range(2)] + [arm11(), arm12(), arm13(), arm14()],
    suppress = suppress(["B018"]),
)
