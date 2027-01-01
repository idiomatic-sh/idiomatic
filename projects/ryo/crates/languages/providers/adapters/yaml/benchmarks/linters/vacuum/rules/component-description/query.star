def arm0():
    sec = select.ast(["block-mapping-pair", "flow-pair"])
    k = field("key", ["flow-node", "block-node"])
    return sec.has(parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent(["block-mapping-pair", "flow-pair"], static_name = "components").has(parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent("document")))))), field("value", ["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"]).has(k, field("value", ["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).no(child(["block-mapping-pair", "flow-pair"], static_name = "$ref"), child(["block-mapping-pair", "flow-pair"], static_name = "description").has(field("value", ["flow-node", "block-node"], string_decoded = not_(""))))))))).has(sec.static_name.is_(["schemas", "parameters", "requestBodies", "responses", "examples", "headers", "links", "callbacks"])).emit(k)

QUERY = query(arm0())
