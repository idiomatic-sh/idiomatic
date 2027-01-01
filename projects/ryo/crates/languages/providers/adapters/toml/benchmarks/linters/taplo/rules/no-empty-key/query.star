def arm0():
    seg = select.ast("key-segment")
    return seg.has(seg.string_decoded.is_(""))

QUERY = query(arm0())
