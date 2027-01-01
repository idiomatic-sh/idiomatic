def arm0(branch):
    ao = select.ast("member")
    prop2 = child("member")
    t2 = field("value", "string")
    prop1 = child("member")
    t1 = field("value", "string")
    base = ao.has(ancestor("json-text").has(child("object").has(child("member", static_name = ["openapi", "swagger"]))), field("value", "array").has(child("object").has(child("member", static_name = "properties").has(field("value", "object").has(prop2.has(field("value", "object").has(child("member", static_name = "type").has(t2))))), after("object").has(child("member", static_name = "properties").has(field("value", "object").has(prop1.has(field("value", "object").has(child("member", static_name = "type").has(t1))))))))).has(ao.static_name.is_("allOf"), prop2.static_name.is_(prop1.static_name), t2.static_name.is_(not_(t1.static_name)))
    if branch == 0:
        return base.has(t1.static_name.is_(not_(["integer", "number"]))).emit(prop2).keyed(ao)
    else:
        return base.has(t2.static_name.is_(not_(["integer", "number"]))).emit(prop2).keyed(ao)

QUERY = query([arm0(branch) for branch in range(2)])
