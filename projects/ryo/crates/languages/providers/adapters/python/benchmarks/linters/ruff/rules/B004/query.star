load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    f = field("func", ["name", "attribute"])
    s = contains("constant", outside = "call")
    return select.ast("call").has(f, s.has(child("string-part"), parent("call-arguments")).no(after("keyword"), before()).count(after(), 1)).has(f.qualified_name.is_(["builtins.hasattr", "builtins.getattr"]), s.string_decoded.is_("__call__"))

def arm1():
    f = field("func", ["name", "attribute"])
    s = contains("constant", outside = "call")
    return select.ast("call").has(f, s.has(child("string-part"), parent("call-arguments")).no(after("keyword"), before("keyword")).count(after(), 1).count(before(), 1)).has(f.qualified_name.is_("builtins.getattr"), s.string_decoded.is_("__call__"))

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress(["B004"]),
)
