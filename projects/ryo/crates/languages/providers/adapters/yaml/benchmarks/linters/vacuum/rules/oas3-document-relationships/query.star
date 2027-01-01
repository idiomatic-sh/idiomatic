def arm0():
    sp = select.ast(["block-mapping-pair", "flow-pair"])
    dv = field("value", ["flow-node", "block-node"])
    ver = field("value", ["flow-node", "block-node"])
    return sp.has(parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent("document"))), field("value", "block-node").has(child("block-sequence").has(child("block-sequence-item").has(child(["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "variables").has(field("value", ["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"]).has(field("value", ["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "default").has(dv), child(["block-mapping-pair", "flow-pair"], static_name = "enum")))))))))))), ancestor("document").has(child(["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "openapi").has(ver.has(ver.string_decoded.matches(r"^3\.[1-9]"))))))).has(sp.static_name.is_("servers")).emit(dv)

def arm1():
    sp = select.ast(["block-mapping-pair", "flow-pair"])
    dv = field("value", ["flow-node", "block-node"])
    ver = field("value", ["flow-node", "block-node"])
    return sp.has(parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent("document"))), field("value", "flow-node").has(child("flow-sequence").has(child("flow-node").has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "variables").has(field("value", ["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"]).has(field("value", ["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "default").has(dv), child(["block-mapping-pair", "flow-pair"], static_name = "enum"))))))))))), ancestor("document").has(child(["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "openapi").has(ver.has(ver.string_decoded.matches(r"^3\.[1-9]"))))))).has(sp.static_name.is_("servers")).emit(dv)

def arm2():
    sp = select.ast(["block-mapping-pair", "flow-pair"])
    dv = field("value", ["flow-node", "block-node"])
    ver = field("value", ["flow-node", "block-node"])
    return sp.has(parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent(["block-mapping-pair", "flow-pair"]).has(parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent(["block-mapping-pair", "flow-pair"], static_name = "paths").has(parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent("document"))))))))), field("value", "block-node").has(child("block-sequence").has(child("block-sequence-item").has(child(["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "variables").has(field("value", ["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"]).has(field("value", ["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "default").has(dv), child(["block-mapping-pair", "flow-pair"], static_name = "enum")))))))))))), ancestor("document").has(child(["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "openapi").has(ver.has(ver.string_decoded.matches(r"^3\.[1-9]"))))))).has(sp.static_name.is_("servers")).emit(dv)

def arm3():
    sp = select.ast(["block-mapping-pair", "flow-pair"])
    dv = field("value", ["flow-node", "block-node"])
    ver = field("value", ["flow-node", "block-node"])
    return sp.has(parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent(["block-mapping-pair", "flow-pair"]).has(parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent(["block-mapping-pair", "flow-pair"], static_name = "paths").has(parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent("document"))))))))), field("value", "flow-node").has(child("flow-sequence").has(child("flow-node").has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "variables").has(field("value", ["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"]).has(field("value", ["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "default").has(dv), child(["block-mapping-pair", "flow-pair"], static_name = "enum"))))))))))), ancestor("document").has(child(["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "openapi").has(ver.has(ver.string_decoded.matches(r"^3\.[1-9]"))))))).has(sp.static_name.is_("servers")).emit(dv)

def arm4():
    sp = select.ast(["block-mapping-pair", "flow-pair"])
    dv = field("value", ["flow-node", "block-node"])
    ver = field("value", ["flow-node", "block-node"])
    return sp.has(parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent(["block-mapping-pair", "flow-pair"], static_name = ["get", "put", "post", "delete", "options", "head", "patch", "trace"]).has(parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent(["block-mapping-pair", "flow-pair"]).has(parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent(["block-mapping-pair", "flow-pair"], static_name = "paths").has(parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent("document")))))))))))), field("value", "block-node").has(child("block-sequence").has(child("block-sequence-item").has(child(["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "variables").has(field("value", ["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"]).has(field("value", ["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "default").has(dv), child(["block-mapping-pair", "flow-pair"], static_name = "enum")))))))))))), ancestor("document").has(child(["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "openapi").has(ver.has(ver.string_decoded.matches(r"^3\.[1-9]"))))))).has(sp.static_name.is_("servers")).emit(dv)

def arm5():
    sp = select.ast(["block-mapping-pair", "flow-pair"])
    dv = field("value", ["flow-node", "block-node"])
    ver = field("value", ["flow-node", "block-node"])
    return sp.has(parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent(["block-mapping-pair", "flow-pair"], static_name = ["get", "put", "post", "delete", "options", "head", "patch", "trace"]).has(parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent(["block-mapping-pair", "flow-pair"]).has(parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent(["block-mapping-pair", "flow-pair"], static_name = "paths").has(parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent("document")))))))))))), field("value", "flow-node").has(child("flow-sequence").has(child("flow-node").has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "variables").has(field("value", ["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"]).has(field("value", ["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "default").has(dv), child(["block-mapping-pair", "flow-pair"], static_name = "enum"))))))))))), ancestor("document").has(child(["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "openapi").has(ver.has(ver.string_decoded.matches(r"^3\.[1-9]"))))))).has(sp.static_name.is_("servers")).emit(dv)

def arm6():
    dp = select.ast(["block-mapping-pair", "flow-pair"])
    dv = field("value", ["flow-node", "block-node"])
    ev = child(["flow-node", "block-node"])
    return dp.has(dv, parent(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "enum").has(field("value", "block-node").has(child("block-sequence").has(child("block-sequence-item").has(ev)))))).has(dp.static_name.is_("default"), ev.string_decoded.is_(dv.string_decoded)).emit(dv)

def arm7():
    dp = select.ast(["block-mapping-pair", "flow-pair"])
    dv = field("value", ["flow-node", "block-node"])
    ev = child("flow-node")
    return dp.has(dv, parent(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "enum").has(field("value", "flow-node").has(child("flow-sequence").has(ev))))).has(dp.static_name.is_("default"), ev.string_decoded.is_(dv.string_decoded)).emit(dv)

def arm8():
    lv = field("value", ["flow-node", "block-node"], string_decoded = not_(""))
    return select.ast("document").has(child(["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "openapi"), contains(["block-mapping-pair", "flow-pair"], static_name = "operationId").has(lv, parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent(["block-mapping-pair", "flow-pair"]).has(parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent(["block-mapping-pair", "flow-pair"], static_name = "links")))))))).no(child(["block-mapping-pair", "flow-pair"], static_name = "paths").has(field("value", ["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(contains(["block-mapping-pair", "flow-pair"], outside = ["block-mapping", "flow-mapping"]).has(parent(["block-mapping", "flow-mapping"]), field("value", ["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"]).has(field("value", ["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "operationId").has(field("value", ["flow-node", "block-node"], string_decoded = lv.string_decoded)))))))))))))).emit(lv)

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
        arm3(),
        arm4(),
        arm5(),
        arm8(),
    ],
    unless = [
        arm6(),
        arm7(),
    ],
)
