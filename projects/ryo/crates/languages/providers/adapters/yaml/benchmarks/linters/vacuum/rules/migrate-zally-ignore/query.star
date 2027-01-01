def arm0():
    pair = select.ast(["block-mapping-pair", "flow-pair"])
    k = field("key", ["flow-node", "block-node"])
    return pair.has(k).has(pair.static_name.is_("x-zally-ignore")).emit(k)

QUERY = query(arm0())
