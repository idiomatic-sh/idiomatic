def arm0():
    n = select.ast(["block-mapping-pair", "flow-pair"])
    m = parent(["block-mapping", "flow-mapping"])
    return n.has(field("value", "flow-node", static_name = "true"), m.has(child(["block-mapping-pair", "flow-pair"], static_name = "enum").has(field("value", "block-node").has(child("block-sequence").no(child("block-sequence-item").has(child("flow-node").has(child("plain-scalar").has(child("null-scalar"))))))))).has(n.static_name.is_("nullable")).emit(m)

def arm1():
    n = select.ast(["block-mapping-pair", "flow-pair"])
    m = parent(["block-mapping", "flow-mapping"])
    return n.has(field("value", "flow-node", static_name = "true"), m.has(child(["block-mapping-pair", "flow-pair"], static_name = "enum").has(field("value", "flow-node").has(child("flow-sequence").no(child("flow-node").has(child("plain-scalar").has(child("null-scalar")))))))).has(n.static_name.is_("nullable")).emit(m)

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
)
