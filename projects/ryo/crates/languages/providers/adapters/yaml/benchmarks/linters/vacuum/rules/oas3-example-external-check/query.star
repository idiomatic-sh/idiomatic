def arm0():
    em = select.ast(["block-mapping-pair", "flow-pair"])
    ex = parent(["block-mapping", "flow-mapping"])
    return em.has(field("value", ["flow-node", "block-node"], string_decoded = not_("")), ex.has(child(["block-mapping-pair", "flow-pair"], static_name = "value"), parent(["block-node", "flow-node"]).has(parent(["block-mapping-pair", "flow-pair"]).has(parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent(["block-mapping-pair", "flow-pair"], static_name = "examples").no(parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent("document")))))))))).has(em.static_name.is_("externalValue")).emit(ex)

QUERY = query(arm0())
