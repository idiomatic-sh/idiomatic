def arm0():
    k = field("key")
    return select.ast("document").has(child(["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "openapi"), child(["block-mapping-pair", "flow-pair"], static_name = "components").has(field("value", ["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "schemas").has(field("value", ["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"]).has(k, field("value", ["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "type")).no(child(["block-mapping-pair", "flow-pair"], static_name = ["example", "examples", "$ref", "allOf", "oneOf", "anyOf", "const", "default"]))))))))))))).emit(k)

def arm1():
    owner = select.ast(["block-mapping-pair", "flow-pair"])
    k = field("key")
    return owner.has(ancestor("document").has(child(["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "openapi")))), field("value", ["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"]).has(k, field("value", ["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "type")).no(child(["block-mapping-pair", "flow-pair"], static_name = ["example", "examples", "$ref", "allOf", "oneOf", "anyOf", "const", "default"]))))))).has(owner.static_name.is_("properties")).emit(k)

def arm2():
    pex = select.ast(["block-mapping-pair", "flow-pair"])
    k = field("key")
    return pex.has(parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent(["block-mapping-pair", "flow-pair"]).has(parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent(["block-mapping-pair", "flow-pair"], static_name = "properties").has(parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent(["block-mapping-pair", "flow-pair"]).has(k)))))))))).has(pex.static_name.is_(["example", "examples"])).emit(k)

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
    unless = arm2(),
)
