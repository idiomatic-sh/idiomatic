def arm0():
    pair = select.ast(["block-mapping-pair", "flow-pair"])
    k = field("key", ["flow-node", "block-node"])
    return pair.has(parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent(["block-mapping-pair", "flow-pair"]).has(parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent(["block-mapping-pair", "flow-pair"], static_name = "paths").has(parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent("document"))))))))), k, field("value", ["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "requestBody")))).has(pair.static_name.is_(["get", "delete"])).emit(k)

QUERY = query(arm0())
