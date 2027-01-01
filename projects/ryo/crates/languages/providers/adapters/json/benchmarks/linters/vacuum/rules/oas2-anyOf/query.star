def arm0():
    k = field("name", "string")
    return select.ast("json-text").has(child("object").has(child("member", static_name = "swagger"), contains("member", static_name = "anyOf").has(k))).emit(k)

QUERY = query(arm0())
