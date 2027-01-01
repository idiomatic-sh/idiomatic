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
    inm = select.ast("member")
    param = parent("object")
    return inm.has(field("value", "string", static_name = "path"), param.no(child("member", static_name = "required").has(field("value", "boolean", text = "true"))), ancestor("json-text").has(child("object").has(child("member", static_name = ["openapi", "swagger"])))).has(inm.static_name.is_("in")).emit(param)

def arm1():
    pm = select.ast("member")
    p2 = child("object")
    nv2 = field("value", "string")
    nv1 = field("value", "string")
    return pm.has(ancestor("json-text").has(child("object").has(child("member", static_name = ["openapi", "swagger"]))), field("value", "array").has(p2.has(child("member", static_name = "in").has(field("value", "string", static_name = "path")), child("member", static_name = "name").has(nv2), after("object").has(child("member", static_name = "in").has(field("value", "string", static_name = "path")), child("member", static_name = "name").has(nv1))))).has(pm.static_name.is_("parameters"), nv2.static_name.is_(nv1.static_name)).emit(nv2).keyed(p2)

def arm2():
    path_m = child("member")
    k = field("name", "string")
    return select.ast("json-text").has(child("object").has(child("member", static_name = ["openapi", "swagger"]), child("member", static_name = "paths").has(field("value", "object").has(path_m.has(path_m.static_name.matches(r"\{[^}]+\}"), k, field("value", "object").has(child("member", static_name = HTTP_METHODS).has(field("value", "object").no(child("member", static_name = "parameters")))).no(child("member", static_name = "parameters"))))))).emit(k).keyed(path_m)

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
    ],
)
