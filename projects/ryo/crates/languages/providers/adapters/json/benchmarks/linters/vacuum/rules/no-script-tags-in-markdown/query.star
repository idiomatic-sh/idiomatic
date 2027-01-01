def arm0():
    m = select.ast("member")
    v = field("value", "string")
    return m.has(v.has(v.static_name.matches(r"<script"), v.string_decoded.matches(r"<script"))).has(m.static_name.is_("description")).emit(v)

QUERY = query(arm0())
