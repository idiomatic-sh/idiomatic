def arm0():
    m = select.ast("member")
    e = child(["string", "number", "boolean", "null", "array", "object"])
    return m.has(field("value", "array").has(e.has(after_same("expression_key")))).has(m.static_name.is_("enum")).emit(e)

QUERY = query(arm0())
