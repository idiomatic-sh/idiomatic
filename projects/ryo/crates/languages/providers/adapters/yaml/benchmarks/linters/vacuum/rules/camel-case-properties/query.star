def arm0():
    props = select.ast(["block-mapping-pair", "flow-pair"])
    k = field("key", ["flow-node", "block-node"])
    return props.has(field("value", ["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"]).has(k.has(k.string_decoded.matches(not_(r"^[a-z][a-z0-9]*(?:[A-Z0-9](?:[a-z0-9]+|$))*$"))))))).no(parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent("document")))).has(props.static_name.is_("properties")).emit(k)

QUERY = query(arm0())
