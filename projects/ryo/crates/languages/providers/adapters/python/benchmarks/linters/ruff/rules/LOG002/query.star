load("python/ruff/noqa-directives.star", "suppress")

def arm0(branch):
    f = field("func", ["name", "attribute"])
    arg = contains("name", outside = "call")
    base = select.ast("call").has(f, arg.has(parent("call-arguments"))).has(arg.field_index.is_(0), f.qualified_name.is_("logging.getLogger"), arg.static_name.is_(["__file__", "__cached__"]))
    if branch == 0:
        return base.has(arg.binding_state.is_(["builtin", "unbound"])).emit(arg)
    else:
        return base.has(arg.binding_id.is_(gt(arg.start))).emit(arg)

def arm1(branch):
    f = field("func", ["name", "attribute"])
    arg = field("value", "name")
    base = select.ast("call").has(f, contains("keyword", outside = "call").has(field("arg", "identifier", text = "name"), arg.first(), parent("call-arguments"))).has(f.qualified_name.is_("logging.getLogger"), arg.static_name.is_(["__file__", "__cached__"]))
    if branch == 0:
        return base.has(arg.binding_state.is_(["builtin", "unbound"])).emit(arg)
    else:
        return base.has(arg.binding_id.is_(gt(arg.start))).emit(arg)

def arm2():
    d = select.ast("name")
    f = field("func", ["name", "attribute"])
    arg = contains("name", outside = "call")
    return d.has(parent("delete").has(parent("module").has(contains("call").has(f, arg.has(parent("call-arguments")))))).has(f.qualified_name.is_("logging.getLogger"), arg.static_name.is_(["__file__", "__cached__"]), d.static_name.is_(arg.static_name), d.start.is_(lt(arg.start))).emit(arg)

QUERY = query(
    [arm0(branch) for branch in range(2)] + [arm1(branch) for branch in range(2)],
    unless = arm2(),
    suppress = suppress(["LOG002"]),
)
