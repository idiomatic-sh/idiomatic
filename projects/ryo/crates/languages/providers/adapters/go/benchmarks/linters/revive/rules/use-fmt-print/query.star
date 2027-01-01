load("go/revive/revive-directives.star", "suppress")

def arm0():
    fn = field("function", "identifier")
    return select.ast("call-expression").has(fn).has(fn.text.is_(["print", "println"]), fn.binding_state.is_("builtin"))

QUERY = query(
    arm0(),
    suppress = suppress(["use-fmt-print"]),
)
