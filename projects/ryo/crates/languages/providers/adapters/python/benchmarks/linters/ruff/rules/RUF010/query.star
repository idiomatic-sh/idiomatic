load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    c = field("value", "call")
    f = field("func", ["name", "attribute"])
    return select.ast("formatted-value").has(parent("f-string-part"), c.has(f, contains(not_(["starred", "keyword"]), outside = "call").has(parent("call-arguments")).no(after(), before()))).no(child("exclamation"), child("equal")).has(f.qualified_name.is_(["builtins.str", "builtins.repr", "builtins.ascii"])).emit(c)

def arm1():
    c = field("value", "call")
    f = field("func", ["name", "attribute"])
    return select.ast("formatted-value").has(parent("f-string-part"), c.has(f, contains("keyword", outside = "call").has(field("arg", "identifier", text = "object"), parent("call-arguments")).no(after(), before()))).no(child("exclamation"), child("equal")).has(f.qualified_name.is_("builtins.str")).emit(c)

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress(["RUF010"]),
)
