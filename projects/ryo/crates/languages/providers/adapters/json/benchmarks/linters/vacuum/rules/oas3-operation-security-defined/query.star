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
    m = child("member")
    k = field("name", "string")
    return select.ast("json-text").has(child("object").has(child("member", static_name = "openapi"), child("member", static_name = "security").has(field("value", "array").has(child("object").has(m.has(k))))).no(child("member", static_name = "components").has(field("value", "object").has(child("member", static_name = "securitySchemes").has(field("value", "object").has(contains("member", outside = "object", static_name = m.static_name).has(parent("object")))))))).emit(k)

def arm1():
    m = child("member")
    k = field("name", "string")
    return select.ast("json-text").has(child("object").has(child("member", static_name = "openapi"), child("member", static_name = "paths").has(field("value", "object").has(child("member").has(field("value", "object").has(child("member", static_name = HTTP_METHODS).has(field("value", "object").has(child("member", static_name = "security").has(field("value", "array").has(child("object").has(m.has(k))))))))))).no(child("member", static_name = "components").has(field("value", "object").has(child("member", static_name = "securitySchemes").has(field("value", "object").has(contains("member", outside = "object", static_name = m.static_name).has(parent("object")))))))).emit(k)

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
)
