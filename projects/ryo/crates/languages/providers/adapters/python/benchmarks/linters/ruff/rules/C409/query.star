load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    c = parent("call")
    f = field("func", "name")
    return select.ast(["tuple", "list"]).has(parent("call-arguments").has(c.has(f))).no(after(), before()).has(f.static_name.is_("tuple"), f.qualified_name.is_("builtins.tuple"), f.binding_state.is_("builtin")).emit(c)

QUERY = query(
    arm0(),
    suppress = suppress(["C409"]),
)
