load("python/ruff/noqa-directives.star", "suppress")

SCOPES = ["function-def", "async-function-def", "class-def"]

def arm0():
    g = select.ast("global")
    gn = field("names", "identifier")
    return g.has(gn).has(g.scope_id.is_(gt(0))).emit(gn)

def arm1():
    g = contains("global", outside = SCOPES)
    gn = field("names", "identifier")
    u = contains("name", outside = SCOPES, binding_access = ["declaration", "write", "read-write"], scope_id = g.scope_id, static_name = gn.text)
    return select.ast(SCOPES).has(g.has(gn), u).has(g.scope_id.is_(gt(0)), u.start.is_(gt(g.start))).emit(gn)

def arm2():
    g = contains("global", outside = SCOPES)
    gn = field("names", "identifier")
    d = contains(SCOPES, outside = SCOPES, scope_id = g.scope_id).has(field("name", "identifier", text = gn.text))
    return select.ast(SCOPES).has(g.has(gn), d).has(g.scope_id.is_(gt(0)), d.start.is_(gt(g.start))).emit(gn)

def arm3():
    g = contains("global", outside = SCOPES)
    gn = field("names", "identifier")
    a = contains("alias", outside = SCOPES, scope_id = g.scope_id).has(field("name", "identifier", text = gn.text)).no(field("asname", "identifier"))
    return select.ast(SCOPES).has(g.has(gn), a).has(g.scope_id.is_(gt(0)), a.start.is_(gt(g.start))).emit(gn)

def arm4():
    g = contains("global", outside = SCOPES)
    gn = field("names", "identifier")
    a = contains("alias", outside = SCOPES, scope_id = g.scope_id).has(field("asname", "identifier", text = gn.text))
    return select.ast(SCOPES).has(g.has(gn), a).has(g.scope_id.is_(gt(0)), a.start.is_(gt(g.start))).emit(gn)

def arm5():
    g = contains("global", outside = SCOPES)
    gn = field("names", "identifier")
    nl = contains("nonlocal", outside = SCOPES, scope_id = g.scope_id).has(field("names", "identifier", text = gn.text, binding_state = not_("unbound")))
    return select.ast(SCOPES).has(g.has(gn), nl).has(g.scope_id.is_(gt(0)), nl.start.is_(gt(g.start))).emit(gn)

def arm6():
    outer = select.ast(["function-def", "async-function-def"])
    g = contains("global")
    gn = field("names", "identifier")
    nl = contains("nonlocal", scope_id = g.scope_id).has(field("names", "identifier", text = gn.text))
    return outer.has(g.has(gn), nl, field("body", "delete").has(field("targets", "name", static_name = gn.text)).first()).has(g.scope_id.is_(gt(0)), nl.start.is_(gt(g.start))).emit(gn)

def arm7():
    g1 = contains("global", outside = SCOPES)
    gn1 = field("names", "identifier")
    g2 = contains("global", outside = SCOPES, scope_id = g1.scope_id).has(field("names", "identifier", text = gn1.text))
    return select.ast(SCOPES).has(g1.has(gn1), g2).has(g1.scope_id.is_(gt(0)), g2.start.is_(gt(g1.start))).emit(gn1)

QUERY = query(
    arm0(),
    unless = [arm1(), arm2(), arm3(), arm4(), arm5(), arm6(), arm7()],
    suppress = suppress(["PLW0602"]),
)
