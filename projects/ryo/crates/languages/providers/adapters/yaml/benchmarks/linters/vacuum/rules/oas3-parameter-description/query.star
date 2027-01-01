def arm0():
    param = child(["block-mapping", "flow-mapping"])
    return select.ast("document").has(child(["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "openapi"), child(["block-mapping-pair", "flow-pair"], static_name = "paths").has(field("value", ["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"]).has(field("value", ["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "parameters").has(field("value", "block-node").has(child("block-sequence").has(child("block-sequence-item").has(child(["block-node", "flow-node"]).has(param.no(child(["block-mapping-pair", "flow-pair"], static_name = "$ref"), child(["block-mapping-pair", "flow-pair"], static_name = "description").has(field("value", ["flow-node", "block-node"], string_decoded = not_("")))))))))))))))))).emit(param)

def arm1():
    param = child(["block-mapping", "flow-mapping"])
    return select.ast("document").has(child(["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "openapi"), child(["block-mapping-pair", "flow-pair"], static_name = "paths").has(field("value", ["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"]).has(field("value", ["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = ["get", "put", "post", "delete", "options", "head", "patch", "trace"]).has(field("value", ["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "parameters").has(field("value", "block-node").has(child("block-sequence").has(child("block-sequence-item").has(child(["block-node", "flow-node"]).has(param.no(child(["block-mapping-pair", "flow-pair"], static_name = "$ref"), child(["block-mapping-pair", "flow-pair"], static_name = "description").has(field("value", ["flow-node", "block-node"], string_decoded = not_(""))))))))))))))))))))).emit(param)

def arm2():
    param = child(["block-mapping", "flow-mapping"])
    return select.ast("document").has(child(["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "openapi"), child(["block-mapping-pair", "flow-pair"], static_name = "paths").has(field("value", ["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"]).has(field("value", ["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "parameters").has(field("value", "flow-node").has(child("flow-sequence").has(child("flow-node").has(param.no(child(["block-mapping-pair", "flow-pair"], static_name = "$ref"), child(["block-mapping-pair", "flow-pair"], static_name = "description").has(field("value", ["flow-node", "block-node"], string_decoded = not_(""))))))))))))))))).emit(param)

def arm3():
    param = child(["block-mapping", "flow-mapping"])
    return select.ast("document").has(child(["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "openapi"), child(["block-mapping-pair", "flow-pair"], static_name = "paths").has(field("value", ["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"]).has(field("value", ["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = ["get", "put", "post", "delete", "options", "head", "patch", "trace"]).has(field("value", ["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "parameters").has(field("value", "flow-node").has(child("flow-sequence").has(child("flow-node").has(param.no(child(["block-mapping-pair", "flow-pair"], static_name = "$ref"), child(["block-mapping-pair", "flow-pair"], static_name = "description").has(field("value", ["flow-node", "block-node"], string_decoded = not_("")))))))))))))))))))).emit(param)

def arm4():
    param = child(["block-mapping", "flow-mapping"])
    return select.ast("document").has(child(["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "openapi"), child(["block-mapping-pair", "flow-pair"], static_name = "components").has(field("value", ["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "parameters").has(field("value", ["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"]).has(field("value", ["block-node", "flow-node"]).has(param.no(child(["block-mapping-pair", "flow-pair"], static_name = "$ref"), child(["block-mapping-pair", "flow-pair"], static_name = "description").has(field("value", ["flow-node", "block-node"], string_decoded = not_(""))))))))))))))).emit(param)

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
        arm3(),
        arm4(),
    ],
)
