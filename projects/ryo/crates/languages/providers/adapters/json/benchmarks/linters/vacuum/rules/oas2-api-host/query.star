def arm0():
    root_obj = child("object")
    return select.ast("json-text").has(root_obj.has(child("member", static_name = "swagger")).no(child("member", static_name = "host").has(field("value", "string", string_decoded = not_(""))))).emit(root_obj)

QUERY = query(arm0())
