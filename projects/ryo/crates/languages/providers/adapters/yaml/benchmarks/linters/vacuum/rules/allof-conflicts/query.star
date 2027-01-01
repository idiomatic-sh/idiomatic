def arm0(branch):
    ao = select.ast(["block-mapping-pair", "flow-pair"])
    prop2 = child(["block-mapping-pair", "flow-pair"])
    t2 = field("value", ["flow-node", "block-node"])
    prop1 = child(["block-mapping-pair", "flow-pair"])
    t1 = field("value", ["flow-node", "block-node"])
    base = ao.has(field("value", ["block-sequence", "flow-sequence"], through = ["block-node", "flow-node"]).has(child(["block-sequence-item", "flow-node"]).has(child(["block-mapping", "flow-mapping"], through = ["block-node", "flow-node"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "properties").has(field("value", ["block-mapping", "flow-mapping"], through = ["block-node", "flow-node"]).has(prop2.has(field("value", ["block-mapping", "flow-mapping"], through = ["block-node", "flow-node"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "type").has(t2)))))), after(["block-sequence-item", "flow-node"]).has(child(["block-mapping", "flow-mapping"], through = ["block-node", "flow-node"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "properties").has(field("value", ["block-mapping", "flow-mapping"], through = ["block-node", "flow-node"]).has(prop1.has(field("value", ["block-mapping", "flow-mapping"], through = ["block-node", "flow-node"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "type").has(t1))))))))), ancestor("document").has(child(["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = ["openapi", "swagger"]))))).has(ao.static_name.is_("allOf"), prop2.static_name.is_(prop1.static_name), t2.string_decoded.is_(not_(t1.string_decoded)))
    if branch == 0:
        return base.has(t1.string_decoded.is_(not_(["integer", "number"]))).emit(prop2).keyed(ao)
    else:
        return base.has(t2.string_decoded.is_(not_(["integer", "number"]))).emit(prop2).keyed(ao)

QUERY = query([arm0(branch) for branch in range(2)])
