def arm0():
    pair = select.ast(["block-mapping-pair", "flow-pair"])
    v = field("value", ["flow-node", "block-node"])
    return pair.has(v).has(pair.static_name.is_("description"), v.string_decoded.matches(r"<script")).emit(v)

QUERY = query(arm0())
