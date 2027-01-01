def arm0():
    pair = select.ast(["block-mapping-pair", "flow-pair"])
    k = field("key", ["flow-node", "block-node"])
    return pair.has(parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent("document"))), k, field("value", ["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).no(child(["block-mapping-pair", "flow-pair"], static_name = "contact").has(field("value", ["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"])))))).has(pair.static_name.is_("info")).emit(k)

QUERY = query(arm0())
