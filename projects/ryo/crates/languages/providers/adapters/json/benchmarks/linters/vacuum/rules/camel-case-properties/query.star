def arm0():
    p = select.ast("member")
    m = child("member", static_name = not_(""))
    k = field("name", "string")
    return p.has(parent("object").has(parent(["member", "array"])), field("value", "object").has(m.has(m.static_name.matches(not_(r"^[a-z][a-z0-9]*(?:[A-Z][a-z0-9]+)*[A-Z]?$")), k))).has(p.static_name.is_("properties")).emit(k)

QUERY = query(arm0())
