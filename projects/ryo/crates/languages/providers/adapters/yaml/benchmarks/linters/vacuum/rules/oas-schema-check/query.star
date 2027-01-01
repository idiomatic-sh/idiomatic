def arm0():
    v = field("value", ["flow-node", "block-node"], string_decoded = not_(["string", "number", "integer", "boolean", "array", "object", "null"]))
    return select.ast("document").has(child(["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "openapi"), child(["block-mapping-pair", "flow-pair"], static_name = "components").has(field("value", ["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "schemas").has(field("value", ["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"]).has(field("value", ["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "type").has(v))))))))))))).emit(v)

def arm1():
    sp = select.ast(["block-mapping-pair", "flow-pair"])
    v = field("value", ["flow-node", "block-node"], string_decoded = not_(["string", "number", "integer", "boolean", "array", "object", "null"]))
    return sp.has(field("value", ["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "type").has(v))), ancestor("document").has(child(["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "openapi"))))).has(sp.static_name.is_(["schema", "items", "additionalProperties", "not"])).emit(v)

def arm2():
    tp = select.ast(["block-mapping-pair", "flow-pair"])
    v = field("value", ["flow-node", "block-node"], string_decoded = not_(["string", "number", "integer", "boolean", "array", "object", "null"]))
    return tp.has(v, ancestor("document").has(child(["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "openapi")))), nearest(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent(["block-mapping-pair", "flow-pair"]).has(parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent(["block-mapping-pair", "flow-pair"], static_name = ["properties", "patternProperties"]))))))).has(tp.static_name.is_("type")).emit(v)

def arm3():
    owner = select.ast(["block-mapping-pair", "flow-pair"])
    v = field("value", ["flow-node", "block-node"], string_decoded = not_(["string", "number", "integer", "boolean", "array", "object", "null"]))
    return owner.has(field("value", "block-node").has(child("block-sequence").has(child("block-sequence-item").has(child(["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "type").has(v)))))), ancestor("document").has(child(["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "openapi"))))).has(owner.static_name.is_(["allOf", "anyOf", "oneOf"])).emit(v)

def arm4():
    owner = select.ast(["block-mapping-pair", "flow-pair"])
    v = field("value", ["flow-node", "block-node"], string_decoded = not_(["string", "number", "integer", "boolean", "array", "object", "null"]))
    return owner.has(field("value", "flow-node").has(child("flow-sequence").has(child("flow-node").has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "type").has(v))))), ancestor("document").has(child(["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "openapi"))))).has(owner.static_name.is_(["allOf", "anyOf", "oneOf"])).emit(v)

def arm5():
    item = child(["flow-node", "block-node"], string_decoded = not_(["string", "number", "integer", "boolean", "array", "object", "null"]))
    return select.ast("block-sequence").has(parent("block-node").has(parent(["block-mapping-pair", "flow-pair"], static_name = "type").has(parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent(["block-mapping-pair", "flow-pair"], static_name = ["schema", "items", "additionalProperties", "not"]))), ancestor("document").has(child(["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "openapi")))))), child("block-sequence-item").has(item)).emit(item)

def arm6():
    item = child(["flow-node", "block-node"], string_decoded = not_(["string", "number", "integer", "boolean", "array", "object", "null"]))
    return select.ast("block-sequence").has(parent("block-node").has(parent(["block-mapping-pair", "flow-pair"], static_name = "type").has(parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent(["block-mapping-pair", "flow-pair"]).has(parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent(["block-mapping-pair", "flow-pair"], static_name = ["properties", "patternProperties"])))))), ancestor("document").has(child(["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "openapi")))))), child("block-sequence-item").has(item)).emit(item)

def arm7():
    item = child(["flow-node", "block-node"], string_decoded = not_(["string", "number", "integer", "boolean", "array", "object", "null"]))
    return select.ast("block-sequence").has(parent("block-node").has(parent(["block-mapping-pair", "flow-pair"], static_name = "type").has(parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent(["block-mapping-pair", "flow-pair"]).has(parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent(["block-mapping-pair", "flow-pair"], static_name = "schemas").has(parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent(["block-mapping-pair", "flow-pair"], static_name = "components").has(parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent("document")))))))))))), ancestor("document").has(child(["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "openapi")))))), child("block-sequence-item").has(item)).emit(item)

def arm8():
    item = child(["flow-node", "block-node"], string_decoded = not_(["string", "number", "integer", "boolean", "array", "object", "null"]))
    return select.ast("block-sequence").has(parent("block-node").has(parent(["block-mapping-pair", "flow-pair"], static_name = "type").has(parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent("block-sequence-item").has(parent("block-sequence").has(parent("block-node").has(parent(["block-mapping-pair", "flow-pair"], static_name = ["allOf", "anyOf", "oneOf"])))))), ancestor("document").has(child(["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "openapi")))))), child("block-sequence-item").has(item)).emit(item)

def arm9():
    item = child("flow-node", string_decoded = not_(["string", "number", "integer", "boolean", "array", "object", "null"]))
    return select.ast("flow-sequence").has(parent("flow-node").has(parent(["block-mapping-pair", "flow-pair"], static_name = "type").has(parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent(["block-mapping-pair", "flow-pair"], static_name = ["schema", "items", "additionalProperties", "not"]))), ancestor("document").has(child(["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "openapi")))))), item).emit(item)

def arm10():
    item = child("flow-node", string_decoded = not_(["string", "number", "integer", "boolean", "array", "object", "null"]))
    return select.ast("flow-sequence").has(parent("flow-node").has(parent(["block-mapping-pair", "flow-pair"], static_name = "type").has(parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent(["block-mapping-pair", "flow-pair"]).has(parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent(["block-mapping-pair", "flow-pair"], static_name = ["properties", "patternProperties"])))))), ancestor("document").has(child(["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "openapi")))))), item).emit(item)

def arm11():
    item = child("flow-node", string_decoded = not_(["string", "number", "integer", "boolean", "array", "object", "null"]))
    return select.ast("flow-sequence").has(parent("flow-node").has(parent(["block-mapping-pair", "flow-pair"], static_name = "type").has(parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent(["block-mapping-pair", "flow-pair"]).has(parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent(["block-mapping-pair", "flow-pair"], static_name = "schemas").has(parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent(["block-mapping-pair", "flow-pair"], static_name = "components").has(parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent("document")))))))))))), ancestor("document").has(child(["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "openapi")))))), item).emit(item)

def arm12():
    item = child("flow-node", string_decoded = not_(["string", "number", "integer", "boolean", "array", "object", "null"]))
    return select.ast("flow-sequence").has(parent("flow-node").has(parent(["block-mapping-pair", "flow-pair"], static_name = "type").has(parent(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent("block-sequence-item").has(parent("block-sequence").has(parent("block-node").has(parent(["block-mapping-pair", "flow-pair"], static_name = ["allOf", "anyOf", "oneOf"])))))), ancestor("document").has(child(["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "openapi")))))), item).emit(item)

QUERY = query(
    [
        arm0(),
        arm1(),
        arm2(),
        arm3(),
        arm4(),
        arm5(),
        arm6(),
        arm7(),
        arm8(),
        arm9(),
        arm10(),
        arm11(),
        arm12(),
    ],
)
