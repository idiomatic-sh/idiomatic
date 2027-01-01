load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    a = field("names", "alias")
    return select.ast("import").has(a.has(field("name", "identifier", text = ["mock", "mock.mock"]))).emit(a)

def arm1(branch):
    attr = select.ast("attribute")
    v = field("value", "name")
    base = attr.has(field("attr", "identifier", text = "mock"), v).has(attr.static_name.is_("mock"), v.static_name.is_("mock"), v.binding_kind.is_("import"))
    if branch == 0:
        return base.has(v.binding_id.is_(lt(v.start)))
    else:
        return base.has(v.binding_depth.is_(0), v.scope_id.is_(gt(0)))

QUERY = query(
    [arm0(), select.ast("import-from").has(field("module", "identifier", text = "mock")).no(child("dot"))] + [arm1(branch) for branch in range(2)],
    suppress = suppress(["UP026"]),
)
