load("python/ruff/noqa-directives.star", "suppress")

IGNORED_RE = r"^(?:_+|_+[a-zA-Z0-9_]*[a-zA-Z0-9]+)$"
SCOPES = ["function-def", "async-function-def", "class-def"]

def arm0():
    t = field("target", "name")
    return select.ast(["for", "async-for"]).has(t).has(t.binding_kind.is_("parameter"), t.binding_access.is_("write"), t.static_name.matches(not_(IGNORED_RE))).emit(t)

def arm1():
    t = contains("name")
    return select.ast(["for", "async-for"]).has(field("target", not_("name")).has(t)).has(t.binding_kind.is_("parameter"), t.binding_access.is_("write"), t.static_name.matches(not_(IGNORED_RE))).emit(t)

def arm2():
    t = field("optional-vars", "name")
    return select.ast("withitem").has(t).has(t.binding_kind.is_("parameter"), t.binding_access.is_("write"), t.static_name.matches(not_(IGNORED_RE))).emit(t)

def arm3():
    t = contains("name")
    return select.ast("withitem").has(field("optional-vars", not_("name")).has(t)).has(t.binding_kind.is_("parameter"), t.binding_access.is_("write"), t.static_name.matches(not_(IGNORED_RE))).emit(t)

def arm4():
    t = field("name", "identifier", starts_with = not_("_"))
    return select.ast("except-handler").has(t).has(t.binding_kind.is_("parameter"), t.binding_access.is_("write")).emit(t)

def arm5():
    t = field("name", "identifier", starts_with = "_", ends_with = "_", text = not_(["_", "__", "___"]))
    return select.ast("except-handler").has(t).has(t.binding_kind.is_("parameter"), t.binding_access.is_("write")).emit(t)

def arm6():
    lp = contains(["for", "async-for"], outside = SCOPES)
    t = field("target", "name", binding_kind = "parameter")
    v_prev = contains("name", outside = SCOPES, binding_id = t.binding_id, binding_access = ["write", "read-write"])
    a = ancestor(["assign", "ann-assign", "aug-assign"], outside = SCOPES)
    return select.ast(["function-def", "async-function-def"]).has(
        lp.has(t),
        v_prev.has(a),
    ).has(a.start.is_(lt(lp.start))).emit(t)

QUERY = query(
    [arm0(), arm1(), arm2(), arm3(), arm4(), arm5()],
    unless = arm6(),
    suppress = suppress(["PLR1704"]),
)
