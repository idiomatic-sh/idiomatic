def arm0():
    root_obj = child("object")
    return select.ast("json-text").has(root_obj.has(child("member", static_name = "openapi")).no(child("member", static_name = "servers").has(field("value", "array").has(child("object"))))).emit(root_obj)

def arm1():
    srv = child("object")
    return select.ast("json-text").has(child("object").has(child("member", static_name = "servers").has(field("value", "array").has(srv.no(child("member", static_name = "url")))))).emit(srv)

def arm2():
    k = field("name", "string")
    v = field("value", "string", static_name = not_("/"))
    return select.ast("json-text").has(child("object").has(child("member", static_name = "servers").has(field("value", "array").has(child("object").has(child("member", static_name = "url").has(k, v.has(v.static_name.matches(r"/$"), v.static_name.matches(not_(r"\{.*\}"))))))))).emit(k)

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
    ],
)
