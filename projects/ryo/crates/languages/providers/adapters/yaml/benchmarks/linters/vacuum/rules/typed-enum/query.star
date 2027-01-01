def arm0():
    em = select.ast(["block-mapping-pair", "flow-pair"])
    bad = child(["integer-scalar", "float-scalar", "boolean-scalar"])
    return em.has(parent(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "type").has(field("value", "flow-node", string_decoded = "string"))), field("value", "block-node").has(child("block-sequence").has(child("block-sequence-item").has(child("flow-node").has(child("plain-scalar").has(bad)))))).has(em.static_name.is_("enum")).emit(bad)

def arm1():
    em = select.ast(["block-mapping-pair", "flow-pair"])
    bad = child(["float-scalar", "string-scalar", "boolean-scalar"])
    return em.has(parent(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "type").has(field("value", "flow-node", string_decoded = "integer"))), field("value", "block-node").has(child("block-sequence").has(child("block-sequence-item").has(child("flow-node").has(child("plain-scalar").has(bad)))))).has(em.static_name.is_("enum")).emit(bad)

def arm2():
    em = select.ast(["block-mapping-pair", "flow-pair"])
    bad = child(["integer-scalar", "float-scalar", "boolean-scalar"])
    return em.has(parent(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "type").has(field("value", "flow-node", string_decoded = "string"))), field("value", "flow-node").has(child("flow-sequence").has(child("flow-node").has(child("plain-scalar").has(bad))))).has(em.static_name.is_("enum")).emit(bad)

def arm3():
    em = select.ast(["block-mapping-pair", "flow-pair"])
    bad = child(["float-scalar", "string-scalar", "boolean-scalar"])
    return em.has(parent(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "type").has(field("value", "flow-node", string_decoded = "integer"))), field("value", "flow-node").has(child("flow-sequence").has(child("flow-node").has(child("plain-scalar").has(bad))))).has(em.static_name.is_("enum")).emit(bad)

def arm4():
    em = select.ast(["block-mapping-pair", "flow-pair"])
    bad = child(["single-quote-scalar", "double-quote-scalar"])
    return em.has(parent(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "type").has(field("value", "flow-node", string_decoded = ["integer", "number", "boolean"]))), field("value", "block-node").has(child("block-sequence").has(child("block-sequence-item").has(child("flow-node").has(bad))))).has(em.static_name.is_("enum")).emit(bad)

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
        arm3(),
        arm4(),
    ],
)
