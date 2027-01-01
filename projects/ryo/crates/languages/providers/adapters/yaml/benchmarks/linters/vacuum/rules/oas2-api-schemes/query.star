def arm0():
    root_map = child(["block-mapping", "flow-mapping"])
    return select.ast("document").has(child(["block-node", "flow-node"]).has(root_map.has(child(["block-mapping-pair", "flow-pair"], static_name = "swagger")).no(child(["block-mapping-pair", "flow-pair"], static_name = "schemes").has(field("value", "block-node").has(child("block-sequence").has(child("block-sequence-item")))), child(["block-mapping-pair", "flow-pair"], static_name = "schemes").has(field("value", "flow-node").has(child("flow-sequence").has(child("flow-node"))))))).emit(root_map)

QUERY = query(arm0())
