COMPONENT_SECTIONS = [
    "schemas",
    "parameters",
    "requestBodies",
    "responses",
    "examples",
    "headers",
    "links",
    "callbacks",
]

def arm0():
    k = field("name", "string")
    return select.ast("json-text").has(child("object").has(child("member", static_name = "components").has(field("value", "object").has(child("member", static_name = COMPONENT_SECTIONS).has(field("value", "object").has(child("member").has(k, field("value", "object").no(child("member", static_name = "$ref"), child("member", static_name = "description").has(field("value", "string", static_name = not_(""))))))))))).emit(k)

QUERY = query(arm0())
