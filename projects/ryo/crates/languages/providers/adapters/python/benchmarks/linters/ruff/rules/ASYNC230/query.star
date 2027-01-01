load("python/ruff/noqa-directives.star", "suppress")

ASYNC_OUTSIDE = ["function-def", "class-def", "lambda"]
SCOPE_OUTSIDE = ["function-def", "async-function-def", "class-def", "lambda"]

def arm0():
    f = field("func", "name")
    return select.ast("call").has(f, ancestor("async-function-def", outside = ASYNC_OUTSIDE)).has(f.qualified_name.is_("builtins.open"), f.binding_state.is_("builtin")).emit(f)

def arm1():
    f = field("func", ["name", "attribute"])
    return select.ast("call").has(f, ancestor("async-function-def", outside = ASYNC_OUTSIDE)).has(f.qualified_name.is_(["io.open", "io.open_code"])).emit(f)

def arm2():
    f = field("func", "attribute")
    pf = field("func", ["name", "attribute"])
    return select.ast("call").has(f.has(field("value", "call").has(pf).first()), ancestor("async-function-def", outside = ASYNC_OUTSIDE)).has(f.static_name.is_("open"), pf.qualified_name.is_("pathlib.Path")).emit(f)

def arm3(assign_kind):
    c = select.ast("call")
    f = field("func", "attribute", static_name = "open")
    recv = field("value", "name")
    lhs = contains("name", outside = SCOPE_OUTSIDE, binding_id = recv.binding_id)
    a = parent(assign_kind)
    pf = field("func", ["name", "attribute"])
    return c.has(
        f.has(recv.first()),
        ancestor("async-function-def", outside = ASYNC_OUTSIDE).has(
            lhs.has(a.has(field("value", "call").has(pf).first())),
        ),
    ).has(pf.qualified_name.is_("pathlib.Path"), a.start.is_(lt(c.start))).emit(f)

def unless_reassigned(assign1_kind, assign2_kind):
    c = select.ast("call")
    f = field("func", "attribute", static_name = "open")
    recv = field("value", "name")
    lhs2 = declaration("name")
    a2 = parent(assign2_kind)
    lhs1 = contains("name", outside = SCOPE_OUTSIDE, binding_id = recv.binding_id)
    a1 = parent(assign1_kind)
    pf1 = field("func", ["name", "attribute"])
    return c.has(
        f.has(recv.has(lhs2.has(a2.has(field("value").first()))).first()),
        ancestor("async-function-def", outside = ASYNC_OUTSIDE).has(
            lhs1.has(a1.has(field("value", "call").has(pf1).first())),
        ),
    ).has(
        pf1.qualified_name.is_("pathlib.Path"),
        a1.start.is_(lt(a2.start)),
        a2.start.is_(lt(c.start)),
    ).emit(f)

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
        arm3("assign"),
        arm3("ann-assign"),
    ],
    unless = [
        unless_reassigned("assign", "assign"),
        unless_reassigned("ann-assign", "assign"),
        unless_reassigned("assign", "ann-assign"),
        unless_reassigned("ann-assign", "ann-assign"),
    ],
    suppress = suppress(["ASYNC230"]),
)
