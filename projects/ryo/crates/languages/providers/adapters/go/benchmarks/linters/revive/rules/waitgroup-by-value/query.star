load("go/revive/revive-directives.star", "suppress")

def arm0():
    qt = field("type", "qualified-type")
    return select.ast("parameter-declaration").has(qt.has(field("name", "type-identifier", text = "WaitGroup")), parent("parameter-list").has(parent(["function-declaration", "method-declaration", "func-literal"]))).has(qt.qualified_name.is_("sync.WaitGroup"))

QUERY = query(
    arm0(),
    suppress = suppress(["waitgroup-by-value"]),
)
