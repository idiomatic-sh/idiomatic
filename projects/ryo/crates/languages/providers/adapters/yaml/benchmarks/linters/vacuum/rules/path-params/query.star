def arm0():
    inp = select.ast(["block-mapping-pair", "flow-pair"])
    param = parent(["block-mapping", "flow-mapping"])
    return inp.has(field("value", ["flow-node", "block-node"], string_decoded = "path"), param.no(child(["block-mapping-pair", "flow-pair"], static_name = "required").has(field("value", ["flow-node", "block-node"]).has(child("plain-scalar").has(child("boolean-scalar", text = "true"))))), ancestor("document").has(child(["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = ["openapi", "swagger"]))))).has(inp.static_name.is_("in")).emit(param)

def arm1():
    pp = select.ast(["block-mapping-pair", "flow-pair"])
    p2 = child(["block-mapping", "flow-mapping"])
    nv2 = field("value", ["flow-node", "block-node"])
    nv1 = field("value", ["flow-node", "block-node"])
    return pp.has(field("value", "block-node").has(child("block-sequence").has(child("block-sequence-item").has(child(["block-node", "flow-node"]).has(p2.has(child(["block-mapping-pair", "flow-pair"], static_name = "in").has(field("value", ["flow-node", "block-node"], string_decoded = "path")), child(["block-mapping-pair", "flow-pair"], static_name = "name").has(nv2))), after("block-sequence-item").has(child(["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "in").has(field("value", ["flow-node", "block-node"], string_decoded = "path")), child(["block-mapping-pair", "flow-pair"], static_name = "name").has(nv1))))))), ancestor("document").has(child(["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = ["openapi", "swagger"]))))).has(pp.static_name.is_("parameters"), nv2.string_decoded.is_(nv1.string_decoded)).emit(nv2).keyed(p2)

def arm2():
    pp = select.ast(["block-mapping-pair", "flow-pair"])
    p2 = child(["block-mapping", "flow-mapping"])
    nv2 = field("value", ["flow-node", "block-node"])
    nv1 = field("value", ["flow-node", "block-node"])
    return pp.has(field("value", "flow-node").has(child("flow-sequence").has(child("flow-node").has(p2.has(child(["block-mapping-pair", "flow-pair"], static_name = "in").has(field("value", ["flow-node", "block-node"], string_decoded = "path")), child(["block-mapping-pair", "flow-pair"], static_name = "name").has(nv2)), after("flow-node").has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "in").has(field("value", ["flow-node", "block-node"], string_decoded = "path")), child(["block-mapping-pair", "flow-pair"], static_name = "name").has(nv1)))))), ancestor("document").has(child(["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = ["openapi", "swagger"]))))).has(pp.static_name.is_("parameters"), nv2.string_decoded.is_(nv1.string_decoded)).emit(nv2).keyed(p2)

def arm3():
    path_p = child(["block-mapping-pair", "flow-pair"])
    k = field("key")
    return select.ast("document").has(child(["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = ["openapi", "swagger"]), child(["block-mapping-pair", "flow-pair"], static_name = "paths").has(field("value", ["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(path_p.has(path_p.static_name.matches(r"\{[^}]+\}"), k, field("value", ["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = ["get", "put", "post", "delete", "options", "head", "patch", "trace"]).has(field("value", ["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).no(child(["block-mapping-pair", "flow-pair"], static_name = "parameters"))))).no(child(["block-mapping-pair", "flow-pair"], static_name = "parameters")))))))))).emit(k).keyed(path_p)

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
        arm3(),
    ],
)
