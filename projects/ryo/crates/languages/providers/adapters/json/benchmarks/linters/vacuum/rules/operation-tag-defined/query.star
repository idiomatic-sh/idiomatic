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
    t = child("string")
    return select.ast("json-text").has(child("object").has(child("member", static_name = "openapi"), child("member", static_name = "paths").has(field("value", "object").has(child("member").has(field("value", "object").has(child("member", static_name = HTTP_METHODS).has(field("value", "object").has(child("member", static_name = "tags").has(field("value", "array").has(t))))))))).no(child("member", static_name = "tags").has(field("value", "array").has(contains("object", outside = "array").has(parent("array"), child("member", static_name = "name").has(field("value", "string", static_name = t.static_name))))))).emit(t)

QUERY = query(arm0())
