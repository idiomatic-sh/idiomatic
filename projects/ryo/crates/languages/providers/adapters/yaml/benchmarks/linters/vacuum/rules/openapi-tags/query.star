def arm0():
    root_map = child(["block-mapping", "flow-mapping"])
    return select.ast("document").has(child(["block-node", "flow-node"]).has(root_map.no(child(["block-mapping-pair", "flow-pair"], static_name = "tags")))).emit(root_map)

def arm1():
    tp = select.ast(["block-mapping-pair", "flow-pair"])
    v = field("value", ["block-node", "flow-node"])
    return tp.has(parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent("document"))), v.no(child("block-sequence"), child("flow-sequence"))).has(tp.static_name.is_("tags")).emit(v)

def arm2():
    tp = select.ast(["block-mapping-pair", "flow-pair"])
    item = child("block-sequence-item")
    return tp.has(parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent("document"))), field("value", ["block-node", "flow-node"]).has(child("block-sequence").has(item.no(child(["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"])))))).has(tp.static_name.is_("tags")).emit(item)

def arm3():
    tp = select.ast(["block-mapping-pair", "flow-pair"])
    item = child("block-sequence-item")
    return tp.has(parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent("document"))), field("value", ["block-node", "flow-node"]).has(child("block-sequence").has(item.has(after_same("expression_key", "block-sequence-item"))))).has(tp.static_name.is_("tags")).emit(item)

def arm4():
    tp = select.ast(["block-mapping-pair", "flow-pair"])
    item = child("flow-node")
    return tp.has(parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent("document"))), field("value", ["block-node", "flow-node"]).has(child("flow-sequence").has(item.has(after_same("expression_key", "flow-node"))))).has(tp.static_name.is_("tags")).emit(item)

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
        arm3(),
        arm4(),
    ],
)
