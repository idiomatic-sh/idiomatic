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
    v = field("value", "string", static_name = not_(""))
    return select.ast("json-text").has(child("object").has(child("member", static_name = ["openapi", "swagger"]), child("member", static_name = "paths").has(field("value", "object").has(child("member").has(field("value", "object").has(child("member", static_name = HTTP_METHODS).has(field("value", "object").has(child("member", static_name = "operationId").has(v))))))))).has(prior_count_in_file(v.static_name).is_(gt(0))).emit(v)

QUERY = query(arm0())
