def arm0():
    container = select.ast("member")
    obj = field("value", "object")
    return container.has(field("value", "object").has(child("member").has(obj.no(child("member", static_name = ["type", "properties", "enum", "items", "anyOf", "additionalProperties", "oneOf", "allOf", "$ref", "const", "patternProperties"]))))).has(container.static_name.is_("properties")).emit(obj)

def arm1():
    obj = field("value", "object")
    return select.ast("json-text").has(child("object").has(child("member", static_name = "components").has(field("value", "object").has(child("member", static_name = "schemas").has(field("value", "object").has(child("member").has(obj.no(child("member", static_name = ["type", "$ref", "enum", "const", "allOf", "anyOf", "oneOf", "properties", "items", "additionalProperties", "patternProperties"]))))))))).emit(obj)

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
)
