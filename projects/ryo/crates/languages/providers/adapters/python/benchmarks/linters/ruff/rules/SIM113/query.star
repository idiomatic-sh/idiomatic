load("python/ruff/noqa-directives.star", "suppress")

SCOPE_OUT = ["function-def", "async-function-def", "class-def"]
SCOPES = ["function-def", "async-function-def", "class-def", "module"]
BODY_OWNERS = [
    "function-def", "async-function-def", "class-def", "module", "if", "for",
    "async-for", "while", "with", "async-with", "try", "except-handler", "match-case",
]

def arm0():
    inc = select.ast("aug-assign", op = "+=")
    idx = field("target", "name")
    lp = parent("for")
    lhs = field("targets", "name")
    return inc.has(
        idx,
        field("value", "constant", numeric_value = 1, numeric_float = 0).first(),
        lp.has(
            parent(BODY_OWNERS).has(field("body", "assign").has(lhs, field("value", "constant", numeric_value = 0, numeric_float = 0, text = not_(["True", "False"])).first())),
        ).no(
            field("orelse", "aug-assign", start = inc.start),
            field("body", "continue"),
            field("body", not_(SCOPE_OUT)).has(contains("continue", outside = SCOPE_OUT)),
        ),
    ).has(lhs.binding_id.is_(idx.binding_id), lhs.start.is_(lt(lp.start)))

def arm1():
    inc = select.ast("aug-assign", op = "+=")
    idx = field("target", "name")
    lp = parent("for")
    lhs = field("elts", "name")
    v = field("elts", "constant", numeric_value = 0, numeric_float = 0, text = not_(["True", "False"]))
    return inc.has(
        idx,
        field("value", "constant", numeric_value = 1, numeric_float = 0).first(),
        lp.has(
            parent(BODY_OWNERS).has(field("body", "assign").has(field("targets", "tuple").has(lhs), field("value", "tuple").has(v).first())),
        ).no(
            field("orelse", "aug-assign", start = inc.start),
            field("body", "continue"),
            field("body", not_(SCOPE_OUT)).has(contains("continue", outside = SCOPE_OUT)),
        ),
    ).has(lhs.field_index.is_(v.field_index), lhs.binding_id.is_(idx.binding_id), lhs.start.is_(lt(lp.start)))

def arm2():
    inc = select.ast("aug-assign", op = "+=")
    idx = field("target", "name")
    lp = parent("for")
    lhs = field("target", "name")
    return inc.has(
        idx,
        field("value", "constant", numeric_value = 1, numeric_float = 0).first(),
        lp.has(
            parent(BODY_OWNERS).has(field("body", "ann-assign").has(lhs, field("value", "constant", numeric_value = 0, numeric_float = 0, text = not_(["True", "False"])).first())),
        ).no(
            field("orelse", "aug-assign", start = inc.start),
            field("body", "continue"),
            field("body", not_(SCOPE_OUT)).has(contains("continue", outside = SCOPE_OUT)),
        ),
    ).has(lhs.binding_id.is_(idx.binding_id), lhs.start.is_(lt(lp.start)))

def arm3():
    inc = field("body", "aug-assign")
    idx = field("target", "name")
    return select.ast("for").has(
        inc.has(idx),
        contains("name", outside = SCOPE_OUT, binding_id = idx.binding_id, binding_access = ["declaration", "write", "read-write"], start = not_(idx.start)).first(),
    ).emit(inc)

def arm4():
    lp = field("body", "for")
    inc = field("body", "aug-assign")
    idx = field("target", "name")
    p = field("body", not_(["assign", "ann-assign"]), end = lt(lp.start))
    return select.ast(BODY_OWNERS).has(
        lp.has(inc.has(idx)),
        p.has(contains("name", outside = SCOPE_OUT, binding_id = idx.binding_id).first()).last(),
    ).has(p.field_index.is_(lp.field_index - 1)).emit(inc)

def arm5():
    lp = field("body", "for")
    inc = field("body", "aug-assign")
    idx = field("target", "name")
    p = field("body", "assign", end = lt(lp.start))
    return select.ast(BODY_OWNERS).has(
        lp.has(inc.has(idx)),
        p.has(field("targets", "name", binding_id = idx.binding_id).first(), field("value", not_("constant")).first()).last(),
    ).has(p.field_index.is_(lp.field_index - 1)).emit(inc)

def arm6(branch):
    lp = field("body", "for")
    v = field("value", "constant")
    inc = field("body", "aug-assign")
    idx = field("target", "name")
    p = field("body", "assign", end = lt(lp.start))
    base = select.ast(BODY_OWNERS).has(
        lp.has(inc.has(idx)),
        p.has(field("targets", "name", binding_id = idx.binding_id).first(), v.first()).last(),
    ).has(p.field_index.is_(lp.field_index - 1))
    if branch == 0:
        return base.has(v.numeric_value.is_(not_(0))).emit(inc)
    elif branch == 1:
        return base.has(v.numeric_float.is_(not_(0))).emit(inc)
    else:
        return base.has(v.text.is_(["True", "False"])).emit(inc)

def arm7():
    lp = field("body", "for")
    inc = field("body", "aug-assign")
    idx = field("target", "name")
    nxt = field("body", not_(["assign", "ann-assign"]), start = gt(lp.end))
    return select.ast(BODY_OWNERS).has(
        lp.has(inc.has(idx)),
        nxt.has(contains("name", outside = SCOPE_OUT, binding_id = idx.binding_id, binding_access = ["read", "read-write"]).first()).first(),
    ).has(nxt.field_index.is_(lp.field_index + 1)).emit(inc)

def arm8():
    lp = contains("for", outside = SCOPE_OUT)
    inc = field("body", "aug-assign")
    idx = field("target", "name", binding_writes = 1)
    return select.ast(SCOPES).has(
        lp.has(inc.has(idx)),
        contains("name", outside = SCOPE_OUT, binding_id = idx.binding_id, binding_access = "read", start = ge(lp.end)).first(),
    ).emit(inc)

def arm9():
    s = select.ast(SCOPES)
    inc = field("body", "aug-assign")
    idx = field("target", "name")
    return s.has(
        contains("for", outside = SCOPE_OUT).has(inc.has(idx)),
        contains("name", binding_id = idx.binding_id).has(ancestor(["function-def", "async-function-def", "lambda"], start = gt(s.start))).first(),
    ).emit(inc)

def arm10():
    lp = select.ast("for")
    inc = field("body", "aug-assign")
    idx = field("target", "name")
    return lp.has(
        inc.has(idx),
        contains("name", binding_id = idx.binding_id).has(ancestor(["function-def", "async-function-def", "lambda"], start = gt(lp.start))).first(),
    ).emit(inc)

def arm11a():
    inc = field("body", "aug-assign")
    idx = field("target", "name")
    return select.ast(SCOPES).has(
        contains("for", outside = SCOPE_OUT).has(inc.has(idx)),
        field("body", ["global", "nonlocal"], scope_id = idx.scope_id).has(field("names", "identifier", text = idx.static_name)).first(),
    ).emit(inc)

def arm11b():
    inc = field("body", "aug-assign")
    idx = field("target", "name")
    return select.ast(SCOPES).has(
        contains("for", outside = SCOPE_OUT).has(inc.has(idx)),
        field("body", not_(SCOPE_OUT)).has(
            contains(["global", "nonlocal"], outside = SCOPE_OUT, scope_id = idx.scope_id).has(field("names", "identifier", text = idx.static_name)).first(),
        ).first(),
    ).emit(inc)

QUERY = query(
    [arm0(), arm1(), arm2()],
    unless = [arm3(), arm4(), arm5()] + [arm6(b) for b in range(3)] + [arm7(), arm8(), arm9(), arm10(), arm11a(), arm11b()],
    suppress = suppress(["SIM113"]),
)
