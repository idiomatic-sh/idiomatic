load("python/ruff/noqa-directives.star", "suppress")

FN_KINDS = ["function-def", "async-function-def"]
FN_LAMBDA = ["function-def", "async-function-def", "lambda"]
IGNORED_RE = r"^(?:_+|_+[a-zA-Z0-9_]*[a-zA-Z0-9]+)$"
SPECIAL_NAMES = ["__tracebackhide__", "__traceback_info__", "__traceback_supplement__", "__debuggerskip__"]

def arm0():
    t = contains("name", binding_reads = 0, binding_depth = gt(0), static_name = not_(SPECIAL_NAMES))
    return select.ast("assign").has(field("targets", ["tuple", "list"]).has(t), field("value", not_(["tuple", "list"])), ancestor(FN_LAMBDA, outside = "class-def")).has(t.static_name.matches(not_(IGNORED_RE))).emit(t)

def arm1():
    t = contains("name", binding_reads = 0, binding_depth = gt(0), static_name = not_(SPECIAL_NAMES))
    return select.ast(["for", "async-for"]).has(field("target", ["tuple", "list"]).has(t), ancestor(FN_LAMBDA, outside = "class-def")).has(t.static_name.matches(not_(IGNORED_RE))).emit(t)

def arm2():
    t = contains("name", binding_reads = 0, binding_depth = gt(0), static_name = not_(SPECIAL_NAMES))
    return select.ast("withitem").has(field("optional-vars", ["tuple", "list"]).has(t), ancestor(FN_LAMBDA, outside = "class-def")).has(t.static_name.matches(not_(IGNORED_RE))).emit(t)

def arm3(branch):
    t = select.ast("name", binding_reads = 0)
    fn = nearest(FN_KINDS)
    base = t.has(fn)
    if branch == 0:
        return base.has(t.binding_id.is_(lt(fn.start)))
    return base.has(t.binding_id.is_(ge(fn.end)))

def arm4():
    n = field("names", "identifier")
    t = contains("name", outside = FN_KINDS, binding_id = n.binding_id)
    return select.ast("nonlocal").has(
        n.has(parent("nonlocal").has(nearest(FN_KINDS).has(t))),
    ).emit(t)

def arm5():
    t1 = select.ast("name", binding_reads = 0, binding_depth = gt(0))
    t2 = contains("name", outside = FN_KINDS, binding_id = t1.binding_id, binding_access = "write", start = gt(t1.start))
    return t1.has(nearest(FN_KINDS).has(t2))

def arm6():
    t = contains("name", outside = FN_KINDS, binding_reads = 0)
    return select.ast("call").has(
        field("func", "name", static_name = "locals", binding_state = "builtin").first(),
        nearest(FN_KINDS).has(t),
    ).emit(t)

def arm7():
    t = select.ast("name", binding_reads = 0, binding_depth = gt(0))
    t0 = contains("name", outside = FN_KINDS, binding_id = t.binding_id, binding_reads = gt(0), end = lt(t.start))
    return t.has(nearest(FN_KINDS).has(t0))

QUERY = query(
    [arm0(), arm1(), arm2()],
    unless = [arm3(branch) for branch in range(2)] + [arm4(), arm5(), arm6(), arm7()],
    suppress = suppress(["RUF059"]),
)
