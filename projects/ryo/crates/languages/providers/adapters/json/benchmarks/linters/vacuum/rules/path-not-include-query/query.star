def arm0():
    k = field("name", "string")
    return select.ast("json-text").has(child("object").has(child("member", static_name = "paths").has(field("value", "object").has(child("member").has(k.has(k.static_name.matches(r"\?"), k.string_decoded.matches(r"\?"))))))).emit(k)

QUERY = query(arm0())
