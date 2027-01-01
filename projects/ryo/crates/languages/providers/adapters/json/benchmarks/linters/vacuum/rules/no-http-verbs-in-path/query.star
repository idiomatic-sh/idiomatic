def arm0():
    m = child("member")
    k = field("name", "string")
    return select.ast("json-text").has(child("object").has(child("member", static_name = "paths").has(field("value", "object").has(m.has(m.static_name.matches(r"(?i)/(get|put|post|delete|options|head|patch|trace)(/|$)"), k))))).emit(k)

QUERY = query(arm0())
