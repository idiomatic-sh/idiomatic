def arm0():
    paths_p = select.ast(["block-mapping-pair", "flow-pair"])
    k = field("key", ["flow-node", "block-node"])
    return paths_p.has(parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent("document"))), field("value", ["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"]).has(k.has(k.string_decoded.matches(r"(?i)/(get|put|post|delete|options|head|patch|trace)(/|$)")))))).has(paths_p.static_name.is_("paths")).emit(k)

QUERY = query(arm0())
