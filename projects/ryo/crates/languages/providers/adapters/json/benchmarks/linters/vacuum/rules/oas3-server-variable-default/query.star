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
    k = field("name", "string")
    def_v = field("value", "string")
    return select.ast("json-text").has(child("object").has(child("member", static_name = "openapi").has(v.has(v.static_name.matches(r"^3\.0\."))), child("member", static_name = "servers").has(field("value", "array").has(child("object").has(child("member", static_name = "variables").has(field("value", "object").has(child("member").has(field("value", "object").has(child("member", static_name = "default").has(k, def_v), child("member", static_name = "enum").has(field("value", "array").no(child("string", static_name = def_v.static_name)))))))))))).emit(k)

def arm1():
    v = field("value", "string")
    k = field("name", "string")
    def_v = field("value", "string")
    return select.ast("json-text").has(child("object").has(child("member", static_name = "openapi").has(v.has(v.static_name.matches(r"^3\.0\."))), child("member", static_name = "paths").has(field("value", "object").has(child("member").has(field("value", "object").has(child("member", static_name = "servers").has(field("value", "array").has(child("object").has(child("member", static_name = "variables").has(field("value", "object").has(child("member").has(field("value", "object").has(child("member", static_name = "default").has(k, def_v), child("member", static_name = "enum").has(field("value", "array").no(child("string", static_name = def_v.static_name)))))))))))))))).emit(k)

def arm2():
    v = field("value", "string")
    k = field("name", "string")
    def_v = field("value", "string")
    return select.ast("json-text").has(child("object").has(child("member", static_name = "openapi").has(v.has(v.static_name.matches(r"^3\.0\."))), child("member", static_name = "paths").has(field("value", "object").has(child("member").has(field("value", "object").has(child("member", static_name = HTTP_METHODS).has(field("value", "object").has(child("member", static_name = "servers").has(field("value", "array").has(child("object").has(child("member", static_name = "variables").has(field("value", "object").has(child("member").has(field("value", "object").has(child("member", static_name = "default").has(k, def_v), child("member", static_name = "enum").has(field("value", "array").no(child("string", static_name = def_v.static_name)))))))))))))))))).emit(k)

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
    ],
)
