def arm0():
    ref_m = select.ast("member")
    k = field("name", "string")
    v = field("value", "string")
    return ref_m.has(k, parent("object").has(child("member", static_name = not_("$ref")), ancestor("object").has(parent("json-text"), child("member", static_name = "openapi").has(v.has(v.static_name.matches(r"^3\.0\.")))))).has(ref_m.static_name.is_("$ref")).emit(k)

def arm1():
    ref_m = select.ast("member")
    k = field("name", "string")
    return ref_m.has(k, parent("object").has(child("member", static_name = not_("$ref")), ancestor("object").has(parent("json-text"), child("member", static_name = "swagger")))).has(ref_m.static_name.is_("$ref")).emit(k)

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
)
