load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    c = field("context-expr", "call")
    f = field("func", "name")
    return select.ast(["with", "async-with"]).has(field("items", "withitem").has(c.has(f))).has(f.binding_kind.is_("import"), f.binding_state.is_("unique-declaration"), f.qualified_name.is_(["threading.Lock", "threading.RLock", "threading.Condition", "threading.Semaphore", "threading.BoundedSemaphore"])).emit(c)

def arm1():
    c = field("context-expr", "call")
    f = field("func", "attribute")
    h = contains("name")
    return select.ast(["with", "async-with"]).has(field("items", "withitem").has(c.has(f.has(h.no(parent("attribute").has(field("value", "name"))))))).has(h.binding_kind.is_("import"), h.binding_state.is_("unique-declaration"), f.qualified_name.is_(["threading.Lock", "threading.RLock", "threading.Condition", "threading.Semaphore", "threading.BoundedSemaphore"])).emit(c)

def arm2():
    c = field("context-expr", "call")
    f = field("func", "attribute")
    h = field("value", "name")
    return select.ast(["with", "async-with"]).has(field("items", "withitem").has(c.has(f.has(h)))).has(h.binding_kind.is_("import"), h.binding_state.is_("unique-declaration"), f.qualified_name.is_(["threading.Lock", "threading.RLock", "threading.Condition", "threading.Semaphore", "threading.BoundedSemaphore"])).emit(c)

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
    ],
    suppress = suppress(["PLW2101"]),
)
