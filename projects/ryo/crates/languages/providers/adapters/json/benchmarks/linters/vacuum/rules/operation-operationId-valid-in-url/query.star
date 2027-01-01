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
    v = field("value", "string")
    return select.ast("json-text").has(child("object").has(child("member", static_name = "paths").has(field("value", "object").has(child("member").has(field("value", "object").has(child("member", static_name = HTTP_METHODS).has(field("value", "object").has(child("member", static_name = "operationId").has(v.has(v.static_name.matches(not_(r"^[A-Za-z0-9\-._~:/?#\[\]@!$&'()*+,;=]*$")))))))))))).emit(v)

QUERY = query(arm0())
