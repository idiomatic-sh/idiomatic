def arm0():
    m = select.ast("member")
    k = field("name", "string")
    return m.has(k).has(m.static_name.is_("x-zally-ignore")).emit(k)

QUERY = query(arm0())
