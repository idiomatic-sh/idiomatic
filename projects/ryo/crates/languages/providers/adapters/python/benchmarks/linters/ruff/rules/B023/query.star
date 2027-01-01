load("python/ruff/noqa-directives.star", "suppress")

LOOPS = ["for", "async-for", "while", "list-comp", "set-comp", "dict-comp", "generator-exp"]
FNS = ["function-def", "async-function-def", "lambda"]
DEF_KINDS = ["function-def", "async-function-def"]

def arm0(branch):
    fn = select.ast(FNS)
    lp = ancestor(LOOPS)
    r = contains("name", binding_access = "read")
    base = fn.has(
        ancestor(LOOPS),
        r.has(lp.has(lp.start.is_(le(fn.start)), lp.end.is_(ge(fn.end)))),
    ).has(r.binding_id.is_(ge(lp.start)), r.binding_id.is_(lt(lp.end)))
    if branch == 0:
        return base.has(r.binding_id.is_(lt(fn.start))).emit(r)
    return base.has(r.binding_id.is_(ge(fn.end))).emit(r)

def unless_fn_args():
    r = contains("name", binding_access = "read")
    return select.ast(FNS).has(ancestor(LOOPS), field("args", "arguments").has(r)).emit(r)

def unless_fn_decs():
    r = contains("name", binding_access = "read")
    return select.ast(DEF_KINDS).has(ancestor(LOOPS), field("decorator-list").has(r)).emit(r)

def unless_fn_ret_direct():
    r = field("returns", "name", binding_access = "read")
    return select.ast(DEF_KINDS).has(ancestor(LOOPS), r).emit(r)

def unless_fn_ret_nested():
    r = contains("name", binding_access = "read")
    return select.ast(DEF_KINDS).has(ancestor(LOOPS), field("returns").has(r)).emit(r)

def unless_fn_tparams():
    r = contains("name", binding_access = "read")
    return select.ast(DEF_KINDS).has(ancestor(LOOPS), field("type-params").has(r)).emit(r)

def arm2():
    lp = select.ast(["for", "async-for"])
    it = field("iter")
    fn = ancestor(FNS)
    r = contains("name", binding_access = "read")
    return lp.has(it.has(r.has(fn))).has(fn.start.is_(ge(it.start)), fn.end.is_(le(it.end)), r.binding_id.is_(ge(lp.start)), r.binding_id.is_(lt(lp.end))).emit(r)

def arm3():
    lp = select.ast(["list-comp", "set-comp", "dict-comp", "generator-exp"])
    it = field("iter")
    fn = ancestor(FNS)
    r = contains("name", binding_access = "read")
    return lp.has(field("generators", "comprehension").has(it.has(r.has(fn)))).has(fn.start.is_(ge(it.start)), fn.end.is_(le(it.end)), r.binding_id.is_(ge(lp.start)), r.binding_id.is_(lt(lp.end))).emit(r)

def arm4():
    r = contains("name", binding_access = "read")
    return select.ast("call").has(field("func", "lambda").has(r), ancestor(LOOPS)).emit(r)

def arm5():
    r = contains("name", binding_access = "read")
    return select.ast("return").has(field("value", "lambda").has(r), ancestor(LOOPS)).emit(r)

def arm6():
    r = contains("name", binding_access = "read")
    return select.ast("keyword").has(field("arg", "identifier", text = "key"), field("value", "lambda").has(r), ancestor(LOOPS)).emit(r)

def arm7(branch):
    r = contains("name", binding_access = "read")
    f = field("func", ["name", "attribute"], static_name = ["map", "filter", "reduce"]).first() if branch == 0 else field("func", ["name", "attribute"], qualified_name = "functools.reduce").first()
    return select.ast("call").has(f, child("call-arguments").has(child("lambda").has(r)), ancestor(LOOPS)).emit(r)

QUERY = query(
    [arm0(0), arm0(1)],
    unless = [
        unless_fn_args(),
        unless_fn_decs(),
        unless_fn_ret_direct(),
        unless_fn_ret_nested(),
        unless_fn_tparams(),
        arm2(),
        arm3(),
        arm4(),
        arm5(),
        arm6(),
        arm7(0),
        arm7(1),
    ],
    suppress = suppress(["B023"]),
)
