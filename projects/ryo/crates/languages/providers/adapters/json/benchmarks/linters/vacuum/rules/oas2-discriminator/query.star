def arm0():
    k = field("name", "string")
    return select.ast("json-text").has(child("object").has(child("member", static_name = "swagger"), child("member", static_name = "definitions").has(field("value", "object").has(child("member").has(field("value", "object").has(child("member", static_name = "discriminator").has(k, field("value", ["number", "boolean", "null", "array", "object"])))))))).emit(k)

def arm1():
    k = field("name", "string")
    dv = field("value", "string", static_name = not_(""))
    return select.ast("json-text").has(child("object").has(child("member", static_name = "swagger"), child("member", static_name = "definitions").has(field("value", "object").has(child("member").has(field("value", "object").has(child("member", static_name = "discriminator").has(k, dv)).no(child("member", static_name = "required").has(field("value", "array").has(child("string", static_name = dv.static_name))))))))).emit(k)

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
)
