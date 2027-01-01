def arm0():
    tp = select.ast(["block-mapping-pair", "flow-pair"])
    tag_m = child(["block-mapping", "flow-mapping"])
    return tp.has(parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent("document"))), field("value", "block-node").has(child("block-sequence").has(child("block-sequence-item").has(child(["block-node", "flow-node"]).has(tag_m.no(child(["block-mapping-pair", "flow-pair"], static_name = "description").has(field("value", ["flow-node", "block-node"], string_decoded = not_(""))))))))).has(tp.static_name.is_("tags")).emit(tag_m)

def arm1():
    tp = select.ast(["block-mapping-pair", "flow-pair"])
    tag_m = child(["block-mapping", "flow-mapping"])
    return tp.has(parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent("document"))), field("value", "flow-node").has(child("flow-sequence").has(child("flow-node").has(tag_m.no(child(["block-mapping-pair", "flow-pair"], static_name = "description").has(field("value", ["flow-node", "block-node"], string_decoded = not_("")))))))).has(tp.static_name.is_("tags")).emit(tag_m)

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
)
