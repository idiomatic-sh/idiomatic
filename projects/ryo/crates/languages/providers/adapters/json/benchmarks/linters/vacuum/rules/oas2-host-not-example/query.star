def arm0():
    v = field("value", "string")
    return select.ast("json-text").has(child("object").has(child("member", static_name = "swagger"), child("member", static_name = "host").has(v.has(v.static_name.matches(r"example\.com"))))).emit(v)

QUERY = query(arm0())
