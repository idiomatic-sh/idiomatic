load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    outer = select.ast("with")
    kw = child("name-token", text = "with")
    it = field("items", "withitem")
    col = child("colon")
    b0 = field("body")
    return outer.has(kw.first(), field("body", "with").has(it.last(), col.first(), b0.first()).first()).no(parent(["with", "async-with"]).count(field("body"), 1)).count(field("body"), 1).has(kw.start.is_(outer.start), b0.field_index.is_(0), col.start.is_(ge(it.end)), col.end.is_(le(b0.start))).emit(kw).span(kw, col)

def arm1():
    outer = select.ast("async-with")
    kw = child("name-token", text = "async")
    it = field("items", "withitem")
    col = child("colon")
    b0 = field("body")
    return outer.has(kw.first(), field("body", "async-with").has(it.last(), col.first(), b0.first()).first()).no(parent(["with", "async-with"]).count(field("body"), 1)).count(field("body"), 1).has(kw.start.is_(outer.start), b0.field_index.is_(0), col.start.is_(ge(it.end)), col.end.is_(le(b0.start))).emit(kw).span(kw, col)

def arm2():
    outer = select.ast(["with", "async-with"])
    kw = child("name-token", text = ["with", "async"])
    it = field("items", "withitem")
    col = child("colon")
    b0 = field("body")
    return outer.has(kw.first(), field("items", "withitem").has(field("context-expr", "call").has(field("func", ["name", "attribute"], qualified_name = ["asyncio.timeout", "asyncio.timeout_at", "anyio.CancelScope", "anyio.fail_after", "anyio.move_on_after", "trio.fail_after", "trio.fail_at", "trio.move_on_after", "trio.move_on_at"]))), field("body", ["with", "async-with"]).has(it.last(), col.first(), b0.first())).count(field("items"), 1).has(kw.start.is_(outer.start), b0.field_index.is_(0), col.start.is_(ge(it.end)), col.end.is_(le(b0.start))).emit(kw).span(kw, col)

def arm3():
    outer = select.ast(["with", "async-with"])
    kw = child("name-token", text = ["with", "async"])
    it = field("items", "withitem")
    col = child("colon")
    b0 = field("body")
    return outer.has(kw.first(), field("body", ["with", "async-with"]).has(it.has(field("context-expr", "call").has(field("func", ["name", "attribute"], qualified_name = ["asyncio.timeout", "asyncio.timeout_at", "anyio.CancelScope", "anyio.fail_after", "anyio.move_on_after", "trio.fail_after", "trio.fail_at", "trio.move_on_after", "trio.move_on_at"]))).first(), col.first(), b0.first()).count(field("items"), 1)).has(kw.start.is_(outer.start), b0.field_index.is_(0), col.start.is_(ge(it.end)), col.end.is_(le(b0.start))).emit(kw).span(kw, col)

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    unless = [
        arm2(),
        arm3(),
    ],
    suppress = suppress(["SIM117"]),
)
