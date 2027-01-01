def arm0():
    owner = select.ast(["block-mapping-pair", "flow-pair"])
    m = child(["block-mapping", "flow-mapping"])
    return owner.has(field("value", ["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"]).has(field("value", ["block-node", "flow-node"]).has(m.no(child(["block-mapping-pair", "flow-pair"], static_name = ["type", "$ref", "enum", "const", "allOf", "anyOf", "oneOf", "properties", "items", "additionalProperties", "patternProperties"]))))))).no(parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent("document")))).has(owner.static_name.is_("properties")).emit(m)

def arm1():
    m = child(["block-mapping", "flow-mapping"])
    return select.ast("document").has(child(["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "components").has(field("value", ["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "schemas").has(field("value", ["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"]).has(field("value", ["block-node", "flow-node"]).has(m.no(child(["block-mapping-pair", "flow-pair"], static_name = ["type", "$ref", "enum", "const", "allOf", "anyOf", "oneOf", "properties", "items", "additionalProperties", "patternProperties"]))))))))))))).emit(m)

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
)
