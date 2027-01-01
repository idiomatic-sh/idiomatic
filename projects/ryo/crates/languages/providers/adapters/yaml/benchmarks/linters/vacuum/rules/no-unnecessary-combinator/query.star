def arm0():
    pair = select.ast(["block-mapping-pair", "flow-pair"])
    k = field("key", ["flow-node", "block-node"])
    return pair.has(k, field("value", ["block-node", "flow-node"]).has(child("block-sequence").count(child("block-sequence-item"), 1))).has(pair.static_name.is_(["anyOf", "oneOf"])).emit(k)

def arm1():
    pair = select.ast(["block-mapping-pair", "flow-pair"])
    k = field("key", ["flow-node", "block-node"])
    return pair.has(k, field("value", "flow-node").has(child("flow-sequence").count(child("flow-node"), 1))).has(pair.static_name.is_(["anyOf", "oneOf"])).emit(k)

def arm2():
    pair = select.ast(["block-mapping-pair", "flow-pair"])
    k = field("key", ["flow-node", "block-node"])
    return pair.has(k, field("value", "block-node").has(child("block-sequence").no(child("block-sequence-item").has(child(["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "$ref"))))).count(child("block-sequence-item"), 1))).has(pair.static_name.is_("allOf")).emit(k)

def arm3():
    pair = select.ast(["block-mapping-pair", "flow-pair"])
    k = field("key", ["flow-node", "block-node"])
    return pair.has(k, field("value", "block-node").has(child("block-sequence").count(child("block-sequence-item"), 1)), parent(["block-mapping", "flow-mapping"]).count(child(["block-mapping-pair", "flow-pair"]), 1)).has(pair.static_name.is_("allOf")).emit(k)

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
        arm3(),
    ],
)
