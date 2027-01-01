def arm0():
    root_map = child(["block-mapping", "flow-mapping"])
    return select.ast("document").has(child(["block-node", "flow-node"]).has(root_map.has(child(["block-mapping-pair", "flow-pair"], static_name = "swagger")).no(child(["block-mapping-pair", "flow-pair"], static_name = "host").has(field("value", ["flow-node", "block-node"], string_decoded = not_("")))))).emit(root_map)

QUERY = query(arm0())
