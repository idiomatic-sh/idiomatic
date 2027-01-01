def arm0():
    oid = select.ast(["block-mapping-pair", "flow-pair"])
    v = field("value", ["flow-node", "block-node"])
    return oid.has(parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent(["block-mapping-pair", "flow-pair"], static_name = ["get", "put", "post", "delete", "options", "head", "patch", "trace"]).has(parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent(["block-mapping-pair", "flow-pair"]).has(parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent(["block-mapping-pair", "flow-pair"], static_name = "paths").has(parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent("document")))))))))))), v).has(oid.static_name.is_("operationId"), v.string_decoded.matches(not_(r"^[A-Za-z0-9\-._~:/?#\[\]@!$&'()*+,;=]*$"))).emit(v)

QUERY = query(arm0())
