def arm0():
    n = select.ast("member")
    obj = parent("object")
    return n.has(field("value", "boolean", static_name = "true"), obj.has(child("member", static_name = "enum").has(field("value", "array").no(child("null"))))).has(n.static_name.is_("nullable")).emit(obj)

def arm1():
    e = select.ast("member")
    obj = parent("object")
    return e.has(obj.has(child("member", static_name = "type").has(field("value", "array").has(child("string", static_name = "null")))), field("value", "array").no(child("null"))).has(e.static_name.is_("enum")).emit(obj)

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
)
