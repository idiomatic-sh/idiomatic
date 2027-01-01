load("python/ruff/noqa-directives.star", "suppress")

FN_KINDS = ["function-def", "async-function-def"]
SCOPES = ["function-def", "async-function-def", "class-def"]

def arm0():
    n = field("names", "identifier")
    return select.ast("nonlocal").has(n, ancestor(FN_KINDS)).has(n.binding_state.is_("unbound")).emit(n)

def arm1():
    n = field("names", "identifier", text = "__class__")
    return select.ast("nonlocal").has(n, ancestor("class-def")).emit(n)

def arm2():
    n = field("names", "identifier")
    return select.ast(FN_KINDS).has(
        contains("nonlocal", outside = FN_KINDS).has(n),
        field("args", "arguments").has(contains("arg", static_name = n.text).first()),
    ).emit(n)

def arm3a():
    n = field("names", "identifier")
    outer = select.ast(FN_KINDS)
    inner = nearest(FN_KINDS)
    return outer.has(
        contains("nonlocal").has(n, inner),
        field("body", "global").has(field("names", "identifier", text = n.text)).first(),
    ).has(inner.start.is_(gt(outer.start))).emit(n)

def arm3b():
    n = field("names", "identifier")
    outer = select.ast(FN_KINDS)
    inner = nearest(FN_KINDS)
    return outer.has(
        contains("nonlocal").has(n, inner),
        field("body", not_(SCOPES)).has(
            contains("global", outside = SCOPES).has(field("names", "identifier", text = n.text)).first(),
        ).first(),
    ).has(inner.start.is_(gt(outer.start))).emit(n)

def arm4():
    nl = contains("nonlocal")
    n = field("names", "identifier")
    return select.ast(FN_KINDS).has(
        nl.has(n),
        contains("name", outside = SCOPES, static_name = n.static_name).has(parent("delete", scope_id = not_(nl.scope_id))).first(),
    ).emit(n)

QUERY = query(
    arm0(),
    unless = [arm1(), arm2(), arm3a(), arm3b(), arm4()],
    suppress = suppress(["PLE0117"]),
)
