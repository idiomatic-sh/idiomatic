def arm0():
    dp = select.ast(["block-mapping-pair", "flow-pair"])
    dk = field("key", ["flow-node", "block-node"])
    dv = field("value", ["flow-node", "block-node"])
    return dp.has(dk, dv, ancestor("document").has(child(["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "swagger"))))).has(dp.static_name.is_("discriminator"), dv.string_decoded.is_(not_(""))).emit(dk)

def arm1():
    dp = select.ast(["block-mapping-pair", "flow-pair"])
    dk = field("key", ["flow-node", "block-node"])
    dv = field("value", ["flow-node", "block-node"])
    rv = child(["flow-node", "block-node"])
    return dp.has(dk, dv, parent(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "required").has(field("value", "block-node").has(child("block-sequence").has(child("block-sequence-item").has(rv))))), ancestor("document").has(child(["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "swagger"))))).has(dp.static_name.is_("discriminator"), rv.string_decoded.is_(dv.string_decoded)).emit(dk)

def arm2():
    dp = select.ast(["block-mapping-pair", "flow-pair"])
    dk = field("key", ["flow-node", "block-node"])
    dv = field("value", ["flow-node", "block-node"])
    rv = child("flow-node")
    return dp.has(dk, dv, parent(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "required").has(field("value", "flow-node").has(child("flow-sequence").has(rv)))), ancestor("document").has(child(["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "swagger"))))).has(dp.static_name.is_("discriminator"), rv.string_decoded.is_(dv.string_decoded)).emit(dk)

QUERY = query(
    arm0(),
    unless = [
        arm1(),
        arm2(),
    ],
)
