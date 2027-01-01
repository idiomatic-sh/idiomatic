def arm0():
    ref_p = select.ast(["block-mapping-pair", "flow-pair"])
    k = field("key", ["flow-node", "block-node"])
    v = field("value", ["flow-node", "block-node"])
    return ref_p.has(k, parent(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = not_("$ref")), ancestor(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent("document")), child(["block-mapping-pair", "flow-pair"], static_name = "openapi").has(v)))).has(ref_p.static_name.is_("$ref"), v.string_decoded.starts_with("3.0.")).emit(k)

def arm1():
    ref_p = select.ast(["block-mapping-pair", "flow-pair"])
    k = field("key", ["flow-node", "block-node"])
    return ref_p.has(k, parent(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = not_("$ref")), ancestor(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent("document")), child(["block-mapping-pair", "flow-pair"], static_name = "swagger")))).has(ref_p.static_name.is_("$ref")).emit(k)

QUERY = query(
    [
        arm0(),
        arm1(),
    ],
)
