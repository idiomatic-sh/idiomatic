def arm0():
    pair = select.ast(["block-mapping-pair", "flow-pair"])
    v = field("value", ["flow-node", "block-node"])
    return pair.has(v, parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent("document")), child(["block-mapping-pair", "flow-pair"], static_name = "swagger"))).has(pair.static_name.is_("host"), v.string_decoded.matches(r"example\.com")).emit(v)

QUERY = query(arm0())
