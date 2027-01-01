def arm0():
    k = field("name", "string")
    return select.ast("json-text").has(child("object").has(child("member", static_name = "info").has(k, field("value", "object").no(child("member", static_name = "description").has(field("value", "string", static_name = not_(""))))))).emit(k)

QUERY = query(arm0())
