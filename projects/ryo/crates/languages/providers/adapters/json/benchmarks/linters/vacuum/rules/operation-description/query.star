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
    return select.ast("json-text").has(child("object").has(child("member", static_name = "paths").has(field("value", "object").has(child("member").has(field("value", "object").has(child("member", static_name = HTTP_METHODS).has(k, field("value", "object").no(child("member", static_name = ["description", "summary"]).has(field("value", "string", static_name = not_(""))))))))))).emit(k)

def arm1():
    k = field("name", "string")
    return select.ast("json-text").has(child("object").has(child("member", static_name = "paths").has(field("value", "object").has(child("member").has(field("value", "object").has(child("member", static_name = HTTP_METHODS).has(field("value", "object").has(child("member", static_name = "requestBody").has(k, field("value", "object").no(child("member", static_name = "$ref"), child("member", static_name = "description").has(field("value", "string", static_name = not_(""))))))))))))).emit(k)

def arm2():
    k = field("name", "string")
    return select.ast("json-text").has(child("object").has(child("member", static_name = "paths").has(field("value", "object").has(child("member").has(field("value", "object").has(child("member", static_name = HTTP_METHODS).has(field("value", "object").has(child("member", static_name = "responses").has(field("value", "object").has(child("member").has(k, field("value", "object").no(child("member", static_name = "$ref"), child("member", static_name = "description").has(field("value", "string", static_name = not_(""))))))))))))))).emit(k)

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
    ],
)
