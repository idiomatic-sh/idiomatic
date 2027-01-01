load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    f = select.ast("name")
    return f.has(parent("call")).has(f.qualified_name.is_("logging.warn"))

def arm1():
    a = select.ast("attribute")
    t = field("attr", "identifier")
    return a.has(t, parent("call")).has(a.qualified_name.is_("logging.warn")).emit(t)

def arm2():
    a = select.ast("attribute")
    t = field("attr", "identifier", text = "warn")
    v = field("value", ["name", "attribute"])
    return a.has(t, v, parent("call")).has(a.static_name.is_("warn"), v.qualified_name.is_(["logging", "flask.current_app.logger"])).emit(t)

def arm3():
    a = select.ast("attribute")
    t = field("attr", "identifier", text = "warn")
    cf = field("func", ["name", "attribute"])
    return a.has(t, field("value", "call").has(cf), parent("call")).has(a.static_name.is_("warn"), cf.qualified_name.is_(["logging.getLogger", "logging.Logger"])).emit(t)

def arm4():
    a = select.ast("attribute")
    t = field("attr", "identifier", text = "warn")
    v = field("value", ["name", "attribute"])
    return a.has(t, v, parent("call")).has(a.static_name.is_("warn"), v.static_name.matches(r"^(?:log.*|.*logger|.*logging|LOG.*|.*LOGGER|.*LOGGING)$")).emit(t)

def arm5():
    a = select.ast("attribute")
    t = field("attr", "identifier", text = "warn")
    v = field("value", ["name", "attribute"])
    return a.has(t, v, parent("call")).has(a.static_name.is_("warn"), v.qualified_name.is_(not_(["logging", "flask.current_app.logger"]))).emit(t)

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
        arm3(),
        arm4(),
    ],
    unless = arm5(),
    suppress = suppress(["G010"]),
)
