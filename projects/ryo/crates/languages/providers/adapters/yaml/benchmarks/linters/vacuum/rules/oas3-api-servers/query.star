def arm0():
    root_map = child(["block-mapping", "flow-mapping"])
    return select.ast("document").has(child(["block-node", "flow-node"]).has(root_map.has(child(["block-mapping-pair", "flow-pair"], static_name = "openapi")).no(child(["block-mapping-pair", "flow-pair"], static_name = "servers").has(field("value", "block-node").has(child("block-sequence").has(child("block-sequence-item")))), child(["block-mapping-pair", "flow-pair"], static_name = "servers").has(field("value", "flow-node").has(child("flow-sequence").has(child("flow-node"))))))).emit(root_map)

def arm1():
    sp = select.ast(["block-mapping-pair", "flow-pair"])
    srv = child(["block-mapping", "flow-mapping"])
    return sp.has(parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent("document"))), field("value", "block-node").has(child("block-sequence").has(child("block-sequence-item").has(child(["block-node", "flow-node"]).has(srv.no(child(["block-mapping-pair", "flow-pair"], static_name = "url"))))))).has(sp.static_name.is_("servers")).emit(srv)

def arm2():
    sp = select.ast(["block-mapping-pair", "flow-pair"])
    srv = child(["block-mapping", "flow-mapping"])
    return sp.has(parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent("document"))), field("value", "flow-node").has(child("flow-sequence").has(child("flow-node").has(srv.no(child(["block-mapping-pair", "flow-pair"], static_name = "url")))))).has(sp.static_name.is_("servers")).emit(srv)

def arm3():
    sp = select.ast(["block-mapping-pair", "flow-pair"])
    k = field("key", ["flow-node", "block-node"])
    v = field("value", ["flow-node", "block-node"])
    return sp.has(parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent("document"))), field("value", "block-node").has(child("block-sequence").has(child("block-sequence-item").has(child(["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "url").has(k, v))))))).has(sp.static_name.is_("servers"), v.string_decoded.is_(not_("/")), v.string_decoded.ends_with("/"), v.string_decoded.matches(not_(r"\{.*\}"))).emit(k)

def arm4():
    sp = select.ast(["block-mapping-pair", "flow-pair"])
    k = field("key", ["flow-node", "block-node"])
    v = field("value", ["flow-node", "block-node"])
    return sp.has(parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent("document"))), field("value", "flow-node").has(child("flow-sequence").has(child("flow-node").has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "url").has(k, v)))))).has(sp.static_name.is_("servers"), v.string_decoded.is_(not_("/")), v.string_decoded.ends_with("/"), v.string_decoded.matches(not_(r"\{.*\}"))).emit(k)

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
        arm3(),
        arm4(),
    ],
)
