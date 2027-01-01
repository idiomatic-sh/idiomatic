def arm0():
    ep = select.ast(["block-mapping-pair", "flow-pair"])
    ev = child("string-scalar")
    return ep.has(field("value", "flow-node").has(child("plain-scalar").has(ev)), nearest(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "type").has(field("value", ["flow-node", "block-node"], string_decoded = ["integer", "number", "boolean", "array", "object"]))), ancestor("document").has(child(["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "openapi"))))).has(ep.static_name.is_("example")).emit(ev)

def arm1():
    ep = select.ast(["block-mapping-pair", "flow-pair"])
    ev = child(["single-quote-scalar", "double-quote-scalar"])
    return ep.has(field("value", "flow-node").has(ev), nearest(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "type").has(field("value", ["flow-node", "block-node"], string_decoded = ["integer", "number", "boolean", "array", "object"]))), ancestor("document").has(child(["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "openapi"))))).has(ep.static_name.is_("example")).emit(ev)

def arm2():
    ep = select.ast(["block-mapping-pair", "flow-pair"])
    ev = child("integer-scalar")
    return ep.has(field("value", "flow-node").has(child("plain-scalar").has(ev)), nearest(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "type").has(field("value", ["flow-node", "block-node"], string_decoded = ["string", "boolean", "array", "object"]))), ancestor("document").has(child(["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "openapi"))))).has(ep.static_name.is_("example")).emit(ev)

def arm3():
    ep = select.ast(["block-mapping-pair", "flow-pair"])
    ev = child("float-scalar")
    return ep.has(field("value", "flow-node").has(child("plain-scalar").has(ev)), nearest(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "type").has(field("value", ["flow-node", "block-node"], string_decoded = ["string", "integer", "boolean", "array", "object"]))), ancestor("document").has(child(["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "openapi"))))).has(ep.static_name.is_("example")).emit(ev)

def arm4():
    ep = select.ast(["block-mapping-pair", "flow-pair"])
    ev = child("boolean-scalar")
    return ep.has(field("value", "flow-node").has(child("plain-scalar").has(ev)), nearest(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "type").has(field("value", ["flow-node", "block-node"], string_decoded = ["string", "integer", "number", "array", "object"]))), ancestor("document").has(child(["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "openapi"))))).has(ep.static_name.is_("example")).emit(ev)

def arm5():
    ep = select.ast(["block-mapping-pair", "flow-pair"])
    ev = child(["block-sequence", "flow-sequence"])
    return ep.has(field("value", ["block-node", "flow-node"]).has(ev), nearest(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "type").has(field("value", ["flow-node", "block-node"], string_decoded = ["string", "integer", "number", "boolean", "object"]))), ancestor("document").has(child(["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "openapi"))))).has(ep.static_name.is_("example")).emit(ev)

def arm6():
    ep = select.ast(["block-mapping-pair", "flow-pair"])
    ev = child(["block-mapping", "flow-mapping"])
    return ep.has(field("value", ["block-node", "flow-node"]).has(ev), nearest(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "type").has(field("value", ["flow-node", "block-node"], string_decoded = ["string", "integer", "number", "boolean", "array"]))), ancestor("document").has(child(["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "openapi"))))).has(ep.static_name.is_("example")).emit(ev)

def arm7():
    en = select.ast(["block-mapping-pair", "flow-pair"])
    ev = field("value", ["flow-node", "block-node"], string_decoded = not_(""))
    return en.has(parent(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "example").has(ev)), field("value", "block-node").has(child("block-sequence").no(child("block-sequence-item").has(child(["flow-node", "block-node"], string_decoded = ev.string_decoded)))), ancestor("document").has(child(["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "openapi"))))).has(en.static_name.is_("enum")).emit(ev)

def arm8():
    en = select.ast(["block-mapping-pair", "flow-pair"])
    ev = field("value", ["flow-node", "block-node"], string_decoded = not_(""))
    return en.has(parent(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "example").has(ev)), field("value", "flow-node").has(child("flow-sequence").no(child(["flow-node", "block-node"], string_decoded = ev.string_decoded))), ancestor("document").has(child(["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "openapi"))))).has(en.static_name.is_("enum")).emit(ev)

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
    ],
)
