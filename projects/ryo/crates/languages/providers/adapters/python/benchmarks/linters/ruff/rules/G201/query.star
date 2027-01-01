load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    f = field("func", "name")
    return select.ast("keyword").has(field("arg", "identifier", text = "exc_info"), field("value", "constant", text = "True").first(), parent("call-arguments").has(parent("call").has(f, ancestor("except-handler", outside = ["function-def", "async-function-def", "class-def"])))).has(f.qualified_name.is_(["logging.error", "logging.Logger.error"])).emit(f)

def arm1():
    f = field("func", "attribute")
    an = field("attr", "identifier")
    return select.ast("keyword").has(field("arg", "identifier", text = "exc_info"), field("value", "constant", text = "True").first(), parent("call-arguments").has(parent("call").has(f.has(an), ancestor("except-handler", outside = ["function-def", "async-function-def", "class-def"])))).has(f.qualified_name.is_(["logging.error", "logging.Logger.error"])).emit(an)

def arm2():
    sf = field("func", ["name", "attribute"])
    f = field("func", "name")
    return select.ast("keyword").has(field("arg", "identifier", text = "exc_info"), field("value", "call").has(sf).first(), parent("call-arguments").has(parent("call").has(f, ancestor("except-handler", outside = ["function-def", "async-function-def", "class-def"])))).has(sf.qualified_name.is_("sys.exc_info"), f.qualified_name.is_(["logging.error", "logging.Logger.error"])).emit(f)

def arm3():
    sf = field("func", ["name", "attribute"])
    f = field("func", "attribute")
    an = field("attr", "identifier")
    return select.ast("keyword").has(field("arg", "identifier", text = "exc_info"), field("value", "call").has(sf).first(), parent("call-arguments").has(parent("call").has(f.has(an), ancestor("except-handler", outside = ["function-def", "async-function-def", "class-def"])))).has(sf.qualified_name.is_("sys.exc_info"), f.qualified_name.is_(["logging.error", "logging.Logger.error"])).emit(an)

def arm4():
    gf = field("func", ["name", "attribute"])
    an = field("attr", "identifier", text = "error")
    return select.ast("keyword").has(field("arg", "identifier", text = "exc_info"), field("value", "constant", text = "True").first(), parent("call-arguments").has(parent("call").has(field("func", "attribute").has(field("value", "name").has(declaration("name").has(parent("assign").has(field("value", "call").has(gf).first()))).first(), an), ancestor("except-handler", outside = ["function-def", "async-function-def", "class-def"])))).has(gf.qualified_name.is_("logging.getLogger")).emit(an)

def arm5():
    sf = field("func", ["name", "attribute"])
    gf = field("func", ["name", "attribute"])
    an = field("attr", "identifier", text = "error")
    return select.ast("keyword").has(field("arg", "identifier", text = "exc_info"), field("value", "call").has(sf).first(), parent("call-arguments").has(parent("call").has(field("func", "attribute").has(field("value", "name").has(declaration("name").has(parent("assign").has(field("value", "call").has(gf).first()))).first(), an), ancestor("except-handler", outside = ["function-def", "async-function-def", "class-def"])))).has(gf.qualified_name.is_("logging.getLogger"), sf.qualified_name.is_("sys.exc_info")).emit(an)

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
        arm3(),
        arm4(),
        arm5(),
    ],
    suppress = suppress(["G201"]),
)
