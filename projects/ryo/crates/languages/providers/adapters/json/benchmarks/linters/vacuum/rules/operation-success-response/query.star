HTTP_METHODS = [
    "get",
    "put",
    "post",
    "delete",
    "options",
    "head",
    "patch",
    "trace",
]

def arm0():
    k = field("name", "string")
    return select.ast("json-text").has(child("object").has(child("member", static_name = "paths").has(field("value", "object").has(child("member").has(field("value", "object").has(child("member", static_name = HTTP_METHODS).has(field("value", "object").has(child("member", static_name = "responses").has(k, field("value", "object").no(child("member", static_name = ["200", "201", "202", "203", "204", "205", "206", "207", "208", "226", "2XX", "2xx", "300", "301", "302", "303", "304", "305", "307", "308", "3XX", "3xx"]))))))))))).emit(k)

QUERY = query(arm0())
