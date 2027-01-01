def arm0():
    head = child(["label", "loop-kw"])
    tail = field("loop-body", "block-expr")
    return select.ast("loop-expr").has(
        head.first(),
        tail.has(child("stmt-list").no(child(not_("attr")))),
    ).emit(head).span(head, tail)

def unless0():
    head = child(["label", "loop-kw"])
    tail = field("loop-body", "block-expr")
    return select.ast(["fn", "const", "static"]).has(
        child("attr").has(
            child("path-meta").has(
                child("path").has(child("path-segment").has(child("name-ref", text = "panic_handler"))).no(child("path")),
            ),
        ),
        contains("loop-expr", outside = ["fn", "const", "static"]).has(head.first(), tail),
    ).emit(head).span(head, tail)

QUERY = query(
    arm0(),
    unless = unless0(),
    suppress = suppress_scoped("clippy::empty_loop,clippy::suspicious,clippy::all"),
)
