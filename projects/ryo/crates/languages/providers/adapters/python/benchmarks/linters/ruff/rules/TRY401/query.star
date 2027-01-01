load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    en = field("name", "identifier")
    f = field("func", ["name", "attribute"], qualified_name = ["logging.exception", "flask.current_app.logger.exception"])
    r = contains("name")
    return select.ast("except-handler").has(en, contains("call").has(f, r.no(ancestor("attribute")))).has(r.binding_id.is_(en.binding_id), r.start.is_(gt(f.end))).emit(r)

def arm1():
    en = field("name", "identifier")
    f = field("func", "attribute")
    base = field("value", "name")
    r = contains("name")
    return select.ast("except-handler").has(en, contains("call").has(f.has(base.first(), field("attr", "identifier", text = "exception")), r.no(ancestor("attribute")))).has(base.static_name.matches(r"^(?:log.*|.*logger|.*logging|LOG.*|.*LOGGER|.*LOGGING)$"), r.binding_id.is_(en.binding_id), r.start.is_(gt(f.end))).emit(r)

def arm2():
    en = field("name", "identifier")
    f = field("func", "attribute")
    r = contains("name")
    return select.ast("except-handler").has(en, contains("call").has(f.has(field("value", "name", binding_kind = "import").first(), field("attr", "identifier", text = "exception")), r)).has(f.qualified_name.is_(not_("logging.exception")), f.qualified_name.is_(not_("flask.current_app.logger.exception")), r.binding_id.is_(en.binding_id)).emit(r)

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    unless = arm2(),
    suppress = suppress(["TRY401"]),
)
