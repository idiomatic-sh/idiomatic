def arm0():
    op = select.ast(["block-mapping-pair", "flow-pair"])
    k = field("key", ["flow-node", "block-node"])
    return op.has(parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent(["block-mapping-pair", "flow-pair"]).has(parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent(["block-mapping-pair", "flow-pair"], static_name = "paths").has(parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent("document"))))))))), k, field("value", ["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).no(child(["block-mapping-pair", "flow-pair"], static_name = ["description", "summary"]).has(field("value", ["flow-node", "block-node"], string_decoded = not_("")))))).has(op.static_name.is_(["get", "put", "post", "delete", "options", "head", "patch", "trace"])).emit(k)

def arm1():
    rb = select.ast(["block-mapping-pair", "flow-pair"])
    k = field("key", ["flow-node", "block-node"])
    return rb.has(parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent(["block-mapping-pair", "flow-pair"], static_name = ["get", "put", "post", "delete", "options", "head", "patch", "trace"]).has(parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent(["block-mapping-pair", "flow-pair"]).has(parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent(["block-mapping-pair", "flow-pair"], static_name = "paths").has(parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent("document")))))))))))), k, field("value", ["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).no(child(["block-mapping-pair", "flow-pair"], static_name = "$ref"), child(["block-mapping-pair", "flow-pair"], static_name = "description").has(field("value", ["flow-node", "block-node"], string_decoded = not_("")))))).has(rb.static_name.is_("requestBody")).emit(k)

def arm2():
    rp = select.ast(["block-mapping-pair", "flow-pair"])
    k = field("key", ["flow-node", "block-node"])
    return rp.has(parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent(["block-mapping-pair", "flow-pair"], static_name = ["get", "put", "post", "delete", "options", "head", "patch", "trace"]).has(parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent(["block-mapping-pair", "flow-pair"]).has(parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent(["block-mapping-pair", "flow-pair"], static_name = "paths").has(parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent("document")))))))))))), field("value", ["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"]).has(k, field("value", ["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).no(child(["block-mapping-pair", "flow-pair"], static_name = "$ref"), child(["block-mapping-pair", "flow-pair"], static_name = "description").has(field("value", ["flow-node", "block-node"], string_decoded = not_(""))))))))).has(rp.static_name.is_("responses")).emit(k)

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
    ],
)
