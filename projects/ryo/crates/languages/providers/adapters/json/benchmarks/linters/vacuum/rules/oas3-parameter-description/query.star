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
    param = child("object")
    return select.ast("json-text").has(child("object").has(child("member", static_name = "openapi"), child("member", static_name = "paths").has(field("value", "object").has(child("member").has(field("value", "object").has(child("member", static_name = "parameters").has(field("value", "array").has(param.no(child("member", static_name = "$ref"), child("member", static_name = "description").has(field("value", "string", static_name = not_("")))))))))))).emit(param)

def arm1():
    param = child("object")
    return select.ast("json-text").has(child("object").has(child("member", static_name = "openapi"), child("member", static_name = "paths").has(field("value", "object").has(child("member").has(field("value", "object").has(child("member", static_name = HTTP_METHODS).has(field("value", "object").has(child("member", static_name = "parameters").has(field("value", "array").has(param.no(child("member", static_name = "$ref"), child("member", static_name = "description").has(field("value", "string", static_name = not_("")))))))))))))).emit(param)

def arm2():
    param = field("value", "object")
    return select.ast("json-text").has(child("object").has(child("member", static_name = "openapi"), child("member", static_name = "components").has(field("value", "object").has(child("member", static_name = "parameters").has(field("value", "object").has(child("member").has(param.no(child("member", static_name = "$ref"), child("member", static_name = "description").has(field("value", "string", static_name = not_(""))))))))))).emit(param)

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
    ],
)
