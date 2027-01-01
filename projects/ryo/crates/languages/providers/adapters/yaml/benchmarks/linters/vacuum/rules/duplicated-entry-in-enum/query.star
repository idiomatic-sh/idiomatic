def arm0():
    p = select.ast("block-mapping-pair")
    item = child("block-sequence-item")
    return p.has(field("value", "block-node").has(child("block-sequence").has(item.has(after_same("expression_key", "block-sequence-item"))))).has(p.static_name.is_("enum")).emit(item)

def arm1():
    p = select.ast(["block-mapping-pair", "flow-pair"])
    item = child("flow-node")
    return p.has(field("value", "flow-node").has(child("flow-sequence").has(item.has(after_same("expression_key", "flow-node"))))).has(p.static_name.is_("enum")).emit(item)

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
)
