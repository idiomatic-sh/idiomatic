def arm0():
    exs = select.ast("member")
    ex = field("value", "object")
    return exs.has(field("value", "object").has(child("member").has(ex.has(child("member", static_name = "value"), child("member", static_name = "externalValue").has(field("value", "string", string_decoded = not_(""))))))).has(exs.static_name.is_("examples")).emit(ex)

QUERY = query(arm0())
