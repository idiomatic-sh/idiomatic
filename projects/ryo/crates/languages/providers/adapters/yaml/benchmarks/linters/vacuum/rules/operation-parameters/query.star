def arm0():
    pp = select.ast(["block-mapping-pair", "flow-pair"])
    item = child("block-sequence-item")
    nv1 = field("value", ["flow-node", "block-node"])
    iv1 = field("value", ["flow-node", "block-node"])
    nv2 = field("value", ["flow-node", "block-node"])
    iv2 = field("value", ["flow-node", "block-node"])
    return pp.has(parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent(["block-mapping-pair", "flow-pair"]).has(parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent(["block-mapping-pair", "flow-pair"], static_name = "paths").has(parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent("document"))))))))), field("value", ["block-node", "flow-node"]).has(child("block-sequence").has(item.has(child(["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "name").has(nv1), child(["block-mapping-pair", "flow-pair"], static_name = "in").has(iv1).first())), after("block-sequence-item").has(child(["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "name").has(nv2), child(["block-mapping-pair", "flow-pair"], static_name = "in").has(iv2).first()))))))).has(pp.static_name.is_("parameters"), nv1.string_decoded.is_(nv2.string_decoded), iv1.string_decoded.is_(iv2.string_decoded)).emit(item)

def arm1():
    pp = select.ast(["block-mapping-pair", "flow-pair"])
    item = child("block-sequence-item")
    nv1 = field("value", ["flow-node", "block-node"])
    iv1 = field("value", ["flow-node", "block-node"])
    nv2 = field("value", ["flow-node", "block-node"])
    iv2 = field("value", ["flow-node", "block-node"])
    return pp.has(parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent(["block-mapping-pair", "flow-pair"], static_name = ["get", "put", "post", "delete", "options", "head", "patch", "trace"]).has(parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent(["block-mapping-pair", "flow-pair"]).has(parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent(["block-mapping-pair", "flow-pair"], static_name = "paths").has(parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent("document")))))))))))), field("value", ["block-node", "flow-node"]).has(child("block-sequence").has(item.has(child(["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "name").has(nv1), child(["block-mapping-pair", "flow-pair"], static_name = "in").has(iv1).first())), after("block-sequence-item").has(child(["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "name").has(nv2), child(["block-mapping-pair", "flow-pair"], static_name = "in").has(iv2).first()))))))).has(pp.static_name.is_("parameters"), nv1.string_decoded.is_(nv2.string_decoded), iv1.string_decoded.is_(iv2.string_decoded)).emit(item)

def arm2():
    pp = select.ast(["block-mapping-pair", "flow-pair"])
    first_body = child("block-sequence-item")
    item = child("block-sequence-item")
    return pp.has(parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent(["block-mapping-pair", "flow-pair"]).has(parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent(["block-mapping-pair", "flow-pair"], static_name = "paths").has(parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent("document"))))))))), field("value", ["block-node", "flow-node"]).has(child("block-sequence").has(first_body.has(child(["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "in").has(field("value", ["flow-node", "block-node"], string_decoded = "body")).first()).first()).first()).first(), item.has(child(["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "in").has(field("value", ["flow-node", "block-node"], string_decoded = ["body", "formData"])).first()).first()).first())))).has(pp.static_name.is_("parameters"), first_body.start.is_(lt(item.start))).emit(item)

def arm3():
    pp = select.ast(["block-mapping-pair", "flow-pair"])
    first_body = child("block-sequence-item")
    item = child("block-sequence-item")
    return pp.has(parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent(["block-mapping-pair", "flow-pair"], static_name = ["get", "put", "post", "delete", "options", "head", "patch", "trace"]).has(parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent(["block-mapping-pair", "flow-pair"]).has(parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent(["block-mapping-pair", "flow-pair"], static_name = "paths").has(parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent("document")))))))))))), field("value", ["block-node", "flow-node"]).has(child("block-sequence").has(first_body.has(child(["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "in").has(field("value", ["flow-node", "block-node"], string_decoded = "body")).first()).first()).first()).first(), item.has(child(["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "in").has(field("value", ["flow-node", "block-node"], string_decoded = ["body", "formData"])).first()).first()).first())))).has(pp.static_name.is_("parameters"), first_body.start.is_(lt(item.start))).emit(item)

def arm4():
    pp = select.ast(["block-mapping-pair", "flow-pair"])
    first_fd = child("block-sequence-item")
    item = child("block-sequence-item")
    return pp.has(parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent(["block-mapping-pair", "flow-pair"]).has(parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent(["block-mapping-pair", "flow-pair"], static_name = "paths").has(parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent("document"))))))))), field("value", ["block-node", "flow-node"]).has(child("block-sequence").has(first_fd.has(child(["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "in").has(field("value", ["flow-node", "block-node"], string_decoded = "formData")).first()).first()).first()).first(), item.has(child(["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "in").has(field("value", ["flow-node", "block-node"], string_decoded = "body")).first()).first()).first())))).has(pp.static_name.is_("parameters"), first_fd.start.is_(lt(item.start))).emit(item)

def arm5():
    pp = select.ast(["block-mapping-pair", "flow-pair"])
    first_fd = child("block-sequence-item")
    item = child("block-sequence-item")
    return pp.has(parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent(["block-mapping-pair", "flow-pair"], static_name = ["get", "put", "post", "delete", "options", "head", "patch", "trace"]).has(parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent(["block-mapping-pair", "flow-pair"]).has(parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent(["block-mapping-pair", "flow-pair"], static_name = "paths").has(parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent("document")))))))))))), field("value", ["block-node", "flow-node"]).has(child("block-sequence").has(first_fd.has(child(["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "in").has(field("value", ["flow-node", "block-node"], string_decoded = "formData")).first()).first()).first()).first(), item.has(child(["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "in").has(field("value", ["flow-node", "block-node"], string_decoded = "body")).first()).first()).first())))).has(pp.static_name.is_("parameters"), first_fd.start.is_(lt(item.start))).emit(item)

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
        arm3(),
        arm4(),
        arm5(),
    ],
)
