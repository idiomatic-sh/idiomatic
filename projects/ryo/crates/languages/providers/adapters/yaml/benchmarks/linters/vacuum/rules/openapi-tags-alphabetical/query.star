def arm0():
    np = select.ast(["block-mapping-pair", "flow-pair"])
    cn = field("value", ["flow-node", "block-node"])
    prev_node = field("value", ["flow-node", "block-node"])
    return np.has(cn, parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent("block-sequence-item").has(parent("block-sequence").has(parent(["block-node", "flow-node"]).has(parent(["block-mapping-pair", "flow-pair"], static_name = "tags").has(parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent("document")))))), prior("block-sequence-item").has(child(["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "name").has(prev_node)).first()).first()))))).has(np.static_name.is_("name"), cn.string_decoded.is_(lt(prev_node.string_decoded))).emit(cn)

def arm1():
    np = select.ast(["block-mapping-pair", "flow-pair"])
    cn = field("value", ["flow-node", "block-node"])
    prev_node = field("value", ["flow-node", "block-node"])
    return np.has(cn, parent(["block-mapping", "flow-mapping"]).has(parent("flow-node").has(parent("flow-sequence").has(parent(["block-node", "flow-node"]).has(parent(["block-mapping-pair", "flow-pair"], static_name = "tags").has(parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent("document")))))), prior("comma").has(prior("flow-node").has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "name").has(prev_node)).first()))))).has(np.static_name.is_("name"), cn.string_decoded.is_(lt(prev_node.string_decoded))).emit(cn)

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
)
