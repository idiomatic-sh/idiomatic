def arm0():
    rp = select.ast(["block-mapping-pair", "flow-pair"])
    req = child(["flow-node", "block-node"], string_decoded = not_(""))
    return rp.has(field("value", "block-node").has(child("block-sequence").has(child("block-sequence-item").has(req))), parent(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "properties").has(field("value", ["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).no(child(["block-mapping-pair", "flow-pair"], static_name = req.string_decoded))))).no(child(["block-mapping-pair", "flow-pair"], static_name = ["allOf", "oneOf", "anyOf", "$ref"])), ancestor("document").has(child(["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = ["openapi", "swagger"]))))).has(rp.static_name.is_("required")).emit(req)

def arm1():
    rp = select.ast(["block-mapping-pair", "flow-pair"])
    req = child(["flow-node", "block-node"], string_decoded = not_(""))
    return rp.has(field("value", "flow-node").has(child("flow-sequence").has(req)), parent(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "properties").has(field("value", ["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).no(child(["block-mapping-pair", "flow-pair"], static_name = req.string_decoded))))).no(child(["block-mapping-pair", "flow-pair"], static_name = ["allOf", "oneOf", "anyOf", "$ref"])), ancestor("document").has(child(["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = ["openapi", "swagger"]))))).has(rp.static_name.is_("required")).emit(req)

def arm2():
    rp = select.ast(["block-mapping-pair", "flow-pair"])
    schema = parent(["block-mapping", "flow-mapping"])
    return rp.has(field("value", "block-node").has(child("block-sequence").has(child("block-sequence-item").has(child(["flow-node", "block-node"], string_decoded = not_(""))))), schema.no(child(["block-mapping-pair", "flow-pair"], static_name = ["properties", "allOf", "oneOf", "anyOf", "$ref"])), ancestor("document").has(child(["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = ["openapi", "swagger"]))))).has(rp.static_name.is_("required")).keyed(schema)

def arm3():
    rp = select.ast(["block-mapping-pair", "flow-pair"])
    schema = parent(["block-mapping", "flow-mapping"])
    return rp.has(field("value", "flow-node").has(child("flow-sequence").has(child(["flow-node", "block-node"], string_decoded = not_("")))), schema.no(child(["block-mapping-pair", "flow-pair"], static_name = ["properties", "allOf", "oneOf", "anyOf", "$ref"])), ancestor("document").has(child(["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = ["openapi", "swagger"]))))).has(rp.static_name.is_("required")).keyed(schema)

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
        arm3(),
    ],
)
