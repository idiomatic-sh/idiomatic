VALID_TYPES = [
    "string",
    "boolean",
    "integer",
    "object",
    "array",
    "null",
    "number",
]

def arm0():
    tm = select.ast("member")
    v = field("value", "string", static_name = not_(VALID_TYPES))
    return tm.has(v.has(v.qualified_name.matches(r"^(/components/schemas/[^/]+|.*/(schema|items|additionalProperties|not)|.*/(properties|patternProperties)/[^/]+|.*/(allOf|anyOf|oneOf)/[0-9]+)/type$"), ancestor("json-text").has(child("object").has(child("member", static_name = "openapi"))))).has(tm.static_name.is_("type")).emit(v)

def arm1():
    tm = select.ast("member")
    item = child("string", static_name = not_(VALID_TYPES))
    return tm.has(field("value", "array").has(item.has(item.qualified_name.matches(r"^(/components/schemas/[^/]+|.*/(schema|items|additionalProperties|not)|.*/(properties|patternProperties)/[^/]+|.*/(allOf|anyOf|oneOf)/[0-9]+)/type/[0-9]+$"), ancestor("json-text").has(child("object").has(child("member", static_name = "openapi")))))).has(tm.static_name.is_("type")).emit(item)

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
)
