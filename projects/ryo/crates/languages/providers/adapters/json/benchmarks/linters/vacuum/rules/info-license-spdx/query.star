def arm0():
    k = field("name", "string")
    return select.ast("json-text").has(child("object").has(child("member", static_name = "info").has(field("value", "object").has(child("member", static_name = "license").has(k, field("value", "object").has(child("member", static_name = "url").has(field("value", "string", static_name = not_(""))), child("member", static_name = "identifier").has(field("value", "string", static_name = not_(""))))))))).emit(k)

QUERY = query(arm0())
