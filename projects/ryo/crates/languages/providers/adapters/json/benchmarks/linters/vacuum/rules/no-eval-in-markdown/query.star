def arm0():
    m = select.ast("member")
    v = field("value", "string")
    return m.has(v.has(v.static_name.matches(r"eval\("), v.string_decoded.matches(r"eval\("))).has(m.static_name.is_("description")).emit(v)

QUERY = query(arm0())
