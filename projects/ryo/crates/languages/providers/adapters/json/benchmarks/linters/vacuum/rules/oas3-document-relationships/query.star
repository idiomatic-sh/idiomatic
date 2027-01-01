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
    ver = field("value", "string")
    dv = field("value", "string")
    return select.ast("json-text").has(child("object").has(child("member", static_name = "openapi").has(ver.has(ver.static_name.matches(r"^3\.[1-9]"))), child("member", static_name = "servers").has(field("value", "array").has(child("object").has(child("member", static_name = "variables").has(field("value", "object").has(child("member").has(field("value", "object").has(child("member", static_name = "default").has(dv), child("member", static_name = "enum").has(field("value", "array").no(child("string", static_name = dv.static_name)))))))))))).emit(dv)

def arm1():
    ver = field("value", "string")
    dv = field("value", "string")
    return select.ast("json-text").has(child("object").has(child("member", static_name = "openapi").has(ver.has(ver.static_name.matches(r"^3\.[1-9]"))), child("member", static_name = "paths").has(field("value", "object").has(child("member").has(field("value", "object").has(child("member", static_name = "servers").has(field("value", "array").has(child("object").has(child("member", static_name = "variables").has(field("value", "object").has(child("member").has(field("value", "object").has(child("member", static_name = "default").has(dv), child("member", static_name = "enum").has(field("value", "array").no(child("string", static_name = dv.static_name)))))))))))))))).emit(dv)

def arm2():
    ver = field("value", "string")
    dv = field("value", "string")
    return select.ast("json-text").has(child("object").has(child("member", static_name = "openapi").has(ver.has(ver.static_name.matches(r"^3\.[1-9]"))), child("member", static_name = "paths").has(field("value", "object").has(child("member").has(field("value", "object").has(child("member", static_name = HTTP_METHODS).has(field("value", "object").has(child("member", static_name = "servers").has(field("value", "array").has(child("object").has(child("member", static_name = "variables").has(field("value", "object").has(child("member").has(field("value", "object").has(child("member", static_name = "default").has(dv), child("member", static_name = "enum").has(field("value", "array").no(child("string", static_name = dv.static_name)))))))))))))))))).emit(dv)

def arm3():
    lv = field("value", "string", static_name = not_(""))
    return select.ast("json-text").has(child("object").has(child("member", static_name = "openapi"), contains("member", static_name = "links").has(field("value", "object").has(child("member").has(field("value", "object").has(child("member", static_name = "operationId").has(lv)))))).no(child("member", static_name = "paths").has(field("value", "object").has(contains("member", outside = "object").has(parent("object"), field("value", "object").has(child("member").has(field("value", "object").has(child("member", static_name = "operationId").has(field("value", "string", static_name = lv.static_name)))))))))).emit(lv)

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
        arm3(),
    ],
)
