def arm0():
    resp_p = select.ast(["block-mapping-pair", "flow-pair"])
    k = field("key", ["flow-node", "block-node"])
    return resp_p.has(parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent(["block-mapping-pair", "flow-pair"], static_name = ["get", "put", "post", "delete", "options", "head", "patch", "trace"]).has(parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent(["block-mapping-pair", "flow-pair"]).has(parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent(["block-mapping-pair", "flow-pair"], static_name = "paths").has(parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent("document")))))))))))), k).has(resp_p.static_name.is_("responses")).emit(k)

def arm1():
    resp_p = select.ast(["block-mapping-pair", "flow-pair"])
    k = field("key", ["flow-node", "block-node"])
    code_p = child(["block-mapping-pair", "flow-pair"])
    return resp_p.has(parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent(["block-mapping-pair", "flow-pair"], static_name = ["get", "put", "post", "delete", "options", "head", "patch", "trace"]).has(parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent(["block-mapping-pair", "flow-pair"]).has(parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent(["block-mapping-pair", "flow-pair"], static_name = "paths").has(parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent("document")))))))))))), k, field("value", ["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(code_p))).has(resp_p.static_name.is_("responses"), code_p.static_name.matches(r"^4[0-9]{2}$")).emit(k)

QUERY = query(
    arm0(),
    unless = arm1(),
)
