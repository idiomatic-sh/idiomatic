def arm0():
    container = select.ast("member")
    k = field("name", "string")
    return container.has(ancestor("json-text").has(child("object").has(child("member", static_name = "openapi"))), field("value", "object").has(child("member").has(field("value", "object").has(child("member", static_name = "type")).no(child("member", static_name = ["examples", "default", "anyOf", "example", "oneOf", "allOf", "$ref", "const"]), child("member", static_name = "properties").has(field("value", "object").has(child("member").has(field("value", "object").has(child("member", static_name = ["examples", "example"])))))), k))).has(container.static_name.is_("properties")).emit(k)

def arm1():
    k = field("name", "string")
    return select.ast("json-text").has(child("object").has(child("member", static_name = "openapi"), child("member", static_name = "components").has(field("value", "object").has(child("member", static_name = "schemas").has(field("value", "object").has(child("member").has(field("value", "object").has(child("member", static_name = "type")).no(child("member", static_name = ["examples", "default", "anyOf", "example", "oneOf", "allOf", "$ref", "const"]), child("member", static_name = "properties").has(field("value", "object").has(child("member").has(field("value", "object").has(child("member", static_name = ["examples", "example"])))))), k))))))).emit(k)

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
)
