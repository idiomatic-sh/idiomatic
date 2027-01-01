load("go/revive/revive-directives.star", "suppress")

def arm0():
    fn = field("function", "identifier")
    return select.ast("defer-statement").has(child("call-expression").has(fn)).has(fn.text.is_("recover"), fn.binding_state.is_("builtin"))

def arm1():
    inner = field("function", "call-expression")
    return select.ast("defer-statement").has(child("call-expression").has(inner)).emit(inner)

QUERY = query(
    [
        select.ast("defer-statement").has(ancestor("for-statement", outside = "func-literal")),
        arm0(),
        arm1(),
    ],
    suppress = suppress(["defer"]),
)
