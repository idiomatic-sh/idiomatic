load("python/ruff/noqa-directives.star", "suppress")

SCOPES = ["function-def", "async-function-def", "class-def"]

def arm0():
    g = contains("global", outside = SCOPES)
    gn = field("names", "identifier")
    u = contains("name", static_name = gn.text, scope_id = g.scope_id)
    return select.ast(SCOPES + ["module"]).has(
        g.has(gn),
        u.no(
            ancestor("arg"),
            ancestor("constant"),
            parent(["function-def", "async-function-def"]),
            ancestor("call-arguments").has(parent("class-def")),
        ),
    ).has(u.start.is_(lt(g.start))).emit(u)

def arm1():
    g = contains("global", outside = SCOPES)
    gn = field("names", "identifier")
    u = contains("name", static_name = gn.text, scope_id = g.scope_id)
    ret = field("returns")
    return select.ast(SCOPES + ["module"]).has(
        g.has(gn),
        u.has(ancestor(["function-def", "async-function-def"]).has(ret)),
    ).has(u.start.is_(lt(g.start)), u.start.is_(ge(ret.start)), u.end.is_(le(ret.end))).emit(u)

QUERY = query(
    arm0(),
    unless = arm1(),
    suppress = suppress(["PLE0118"]),
)
