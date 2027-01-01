load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    sf = field("func", ["name", "attribute"])
    c = parent("call")
    f = field("func", ["name", "attribute"])
    return select.ast("call").has(sf, parent("call-arguments").has(c.has(f))).no(after()).has(f.qualified_name.is_(["builtins.list", "builtins.reversed"]), sf.qualified_name.is_("builtins.sorted")).emit(c)

QUERY = query(
    arm0(),
    suppress = suppress(["C413"]),
)
