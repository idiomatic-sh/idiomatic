load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    k = field("key", not_(["call", "compare", "if-exp", "slice", "joined-str", "template-str", "lambda", "list", "set", "dict", "list-comp", "set-comp", "dict-comp", "generator-exp", "named-expr", "await", "yield", "yield-from", "starred"]))
    return select.ast("dict-comp").has(k.no(contains(["call", "compare", "if-exp", "slice", "joined-str", "template-str", "lambda", "list", "set", "dict", "list-comp", "set-comp", "dict-comp", "generator-exp", "named-expr", "await", "yield", "yield-from", "starred"]))).emit(k)

def arm1():
    dc = select.ast("dict-comp")
    k = field("key", "name")
    return dc.has(k).has(k.binding_id.is_(ge(dc.start)), k.binding_id.is_(lt(dc.end))).emit(k)

def arm2():
    dc = select.ast("dict-comp")
    k = field("key")
    n = contains("name")
    return dc.has(k.has(n)).has(n.binding_id.is_(ge(dc.start)), n.binding_id.is_(lt(dc.end))).emit(k)

QUERY = query(
    arm0(),
    unless = [
        arm1(),
        arm2(),
    ],
    suppress = suppress(["B035", "RUF011"]),
)
