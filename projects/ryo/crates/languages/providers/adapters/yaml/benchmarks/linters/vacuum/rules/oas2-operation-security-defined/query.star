def arm0():
    sec_list = select.ast(["block-mapping-pair", "flow-pair"])
    sec_p = child(["block-mapping-pair", "flow-pair"])
    k = field("key", ["flow-node", "block-node"])
    return sec_list.has(parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent("document"))), field("value", "block-node").has(child("block-sequence").has(child("block-sequence-item").has(child(["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(sec_p.has(k)))))), ancestor("document").has(child(["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "swagger").first()).no(child(["block-mapping-pair", "flow-pair"], static_name = "securityDefinitions").has(field("value", ["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(contains(["block-mapping-pair", "flow-pair"], outside = ["block-mapping", "flow-mapping"], static_name = sec_p.static_name).has(parent(["block-mapping", "flow-mapping"])))))))).first()).has(sec_list.static_name.is_("security")).emit(k)

def arm1():
    sec_list = select.ast(["block-mapping-pair", "flow-pair"])
    sec_p = child(["block-mapping-pair", "flow-pair"])
    k = field("key", ["flow-node", "block-node"])
    return sec_list.has(parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent(["block-mapping-pair", "flow-pair"], static_name = ["get", "put", "post", "delete", "options", "head", "patch"]).has(parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent(["block-mapping-pair", "flow-pair"]).has(parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent(["block-mapping-pair", "flow-pair"], static_name = "paths").has(parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent("document")))))))))))), field("value", "block-node").has(child("block-sequence").has(child("block-sequence-item").has(child(["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(sec_p.has(k)))))), ancestor("document").has(child(["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "swagger").first()).no(child(["block-mapping-pair", "flow-pair"], static_name = "securityDefinitions").has(field("value", ["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(contains(["block-mapping-pair", "flow-pair"], outside = ["block-mapping", "flow-mapping"], static_name = sec_p.static_name).has(parent(["block-mapping", "flow-mapping"])))))))).first()).has(sec_list.static_name.is_("security")).emit(k)

def arm2():
    sec_list = select.ast(["block-mapping-pair", "flow-pair"])
    sec_p = child(["block-mapping-pair", "flow-pair"])
    k = field("key", ["flow-node", "block-node"])
    return sec_list.has(parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent("document"))), field("value", "flow-node").has(child("flow-sequence").has(child("flow-node").has(child(["block-mapping", "flow-mapping"]).has(sec_p.has(k))))), ancestor("document").has(child(["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "swagger").first()).no(child(["block-mapping-pair", "flow-pair"], static_name = "securityDefinitions").has(field("value", ["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(contains(["block-mapping-pair", "flow-pair"], outside = ["block-mapping", "flow-mapping"], static_name = sec_p.static_name).has(parent(["block-mapping", "flow-mapping"])))))))).first()).has(sec_list.static_name.is_("security")).emit(k)

def arm3():
    sec_list = select.ast(["block-mapping-pair", "flow-pair"])
    sec_p = child(["block-mapping-pair", "flow-pair"])
    k = field("key", ["flow-node", "block-node"])
    return sec_list.has(parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent(["block-mapping-pair", "flow-pair"], static_name = ["get", "put", "post", "delete", "options", "head", "patch"]).has(parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent(["block-mapping-pair", "flow-pair"]).has(parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent(["block-mapping-pair", "flow-pair"], static_name = "paths").has(parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent("document")))))))))))), field("value", "flow-node").has(child("flow-sequence").has(child("flow-node").has(child(["block-mapping", "flow-mapping"]).has(sec_p.has(k))))), ancestor("document").has(child(["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "swagger").first()).no(child(["block-mapping-pair", "flow-pair"], static_name = "securityDefinitions").has(field("value", ["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(contains(["block-mapping-pair", "flow-pair"], outside = ["block-mapping", "flow-mapping"], static_name = sec_p.static_name).has(parent(["block-mapping", "flow-mapping"])))))))).first()).has(sec_list.static_name.is_("security")).emit(k)

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
        arm3(),
    ],
)
