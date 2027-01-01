def arm0():
    k = field("name", "string")
    return select.ast("json-text").has(child("object").has(child("member", static_name = "paths").has(field("value", "object").has(child("member").has(field("value", "object").has(child("member", static_name = ["get", "delete"]).has(k, field("value", "object").has(child("member", static_name = "requestBody"))))))))).emit(k)

QUERY = query(arm0())
