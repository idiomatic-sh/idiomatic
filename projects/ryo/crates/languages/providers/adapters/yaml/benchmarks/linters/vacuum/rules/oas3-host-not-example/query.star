def arm0():
    v = field("value", ["flow-node", "block-node"])
    return select.ast("document").has(child(["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "openapi"), child(["block-mapping-pair", "flow-pair"], static_name = "servers").has(field("value", "block-node").has(child("block-sequence").has(child("block-sequence-item").has(child(["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "url").has(v.has(v.string_decoded.matches(r"example\.com")))))))))))).emit(v)

def arm1():
    v = field("value", ["flow-node", "block-node"])
    return select.ast("document").has(child(["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "openapi"), child(["block-mapping-pair", "flow-pair"], static_name = "servers").has(field("value", "flow-node").has(child("flow-sequence").has(child("flow-node").has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "url").has(v.has(v.string_decoded.matches(r"example\.com"))))))))))).emit(v)

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
)
