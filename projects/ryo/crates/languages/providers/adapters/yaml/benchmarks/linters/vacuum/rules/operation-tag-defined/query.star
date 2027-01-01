METHODS = [
    "get",
    "put",
    "post",
    "delete",
    "options",
    "head",
    "patch",
    "trace",
]

def arm0():
    tv = child(["block-node", "flow-node"], through = "block-sequence-item")
    return select.ast(["block-mapping", "flow-mapping"]).has(parent(["block-node", "flow-node"]).has(parent("document")), child(["block-mapping-pair", "flow-pair"], static_name = "paths").has(child(["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"]).has(child(["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = METHODS).has(child(["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "tags").has(field("value", ["block-node", "flow-node"]).has(child(["block-sequence", "flow-sequence"]).has(tv))))))))))))).no(child(["block-mapping-pair", "flow-pair"], static_name = "tags").has(field("value", "block-node").has(child("block-sequence").has(contains("block-sequence-item", outside = "block-sequence").has(parent("block-sequence"), child(["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "name").has(field("value", ["block-node", "flow-node"], string_decoded = tv.string_decoded)))))))), child(["block-mapping-pair", "flow-pair"], static_name = "tags").has(field("value", "flow-node").has(child("flow-sequence").has(contains("flow-node", outside = "flow-sequence").has(parent("flow-sequence"), child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = "name").has(field("value", ["block-node", "flow-node"], string_decoded = tv.string_decoded)))))))).emit(tv)

QUERY = query(arm0())
