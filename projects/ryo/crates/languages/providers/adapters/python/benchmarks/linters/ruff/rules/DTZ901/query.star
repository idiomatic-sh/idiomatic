load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    n = select.ast("attribute")
    return n.has(field("value", ["name", "attribute"], qualified_name = "datetime.datetime")).no(parent("attribute").has(parent("call"))).has(n.qualified_name.is_(["datetime.datetime.max", "datetime.datetime.min"]))

def arm1():
    n = select.ast("attribute")
    a = parent("attribute")
    return n.has(field("value", ["name", "attribute"], qualified_name = "datetime.datetime"), a.has(parent("call"))).has(n.qualified_name.is_(["datetime.datetime.max", "datetime.datetime.min"]), a.static_name.is_(not_("time")))

def arm2():
    kw = select.ast("keyword")
    r = field("func", "attribute")
    n = field("value", "attribute")
    return kw.has(parent("call-arguments").has(parent("call").has(r.has(n.has(field("value", ["name", "attribute"], qualified_name = "datetime.datetime"))))), field("arg", "identifier")).has(n.qualified_name.is_(["datetime.datetime.max", "datetime.datetime.min"]), r.static_name.is_("replace"), kw.static_name.is_("tzinfo")).emit(n)

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    unless = arm2(),
    suppress = suppress(["DTZ901"]),
)
