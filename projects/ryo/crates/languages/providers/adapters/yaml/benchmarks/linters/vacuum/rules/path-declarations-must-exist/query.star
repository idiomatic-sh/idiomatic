def arm0():
    k = field("key", ["flow-node", "block-node"])
    return select.ast(["block-mapping-pair", "flow-pair"]).has(k, parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent(["block-mapping-pair", "flow-pair"], static_name = "paths").has(parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent("document"))))))).has(k.string_decoded.matches(r"\{\}")).emit(k)

QUERY = query(arm0())
