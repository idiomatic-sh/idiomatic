load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    f = field("func", ["name", "attribute"])
    return select.ast("keyword").has(parent("call-arguments").has(parent("call").has(f, nearest(["except-handler", "function-def", "async-function-def", "class-def"]).has(child("name-token", text = "except")))), field("arg", "identifier", text = "exc_info"), field("value", "constant", text = "True")).has(f.qualified_name.is_(["logging.exception", "logging.Logger.exception"]))

def arm1():
    f = field("func", ["name", "attribute"])
    sf = field("func", ["name", "attribute"])
    return select.ast("keyword").has(parent("call-arguments").has(parent("call").has(f, nearest(["except-handler", "function-def", "async-function-def", "class-def"]).has(child("name-token", text = "except")))), field("arg", "identifier", text = "exc_info"), field("value", "call").has(sf)).has(f.qualified_name.is_(["logging.exception", "logging.Logger.exception"]), sf.qualified_name.is_("sys.exc_info"))

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    suppress = suppress(["G202"]),
)
