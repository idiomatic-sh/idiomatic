def arm0():
    dp = select.ast(["block-mapping-pair", "flow-pair"])
    v = field("value", ["flow-node", "block-node"])
    return dp.has(v, ancestor("document").has(child(["block-node", "flow-node"]).has(child(["block-mapping", "flow-mapping"]).has(child(["block-mapping-pair", "flow-pair"], static_name = ["openapi", "swagger"]))))).has(dp.static_name.is_(["description", "summary"]), v.string_decoded.is_(not_("")), prior_count_in_file(v.string_decoded).is_(gt(0))).emit(v)

QUERY = query(arm0())
