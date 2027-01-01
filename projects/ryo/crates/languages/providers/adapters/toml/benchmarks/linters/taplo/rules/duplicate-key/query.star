def arm0():
    k = field("key", "key")
    return select.ast("pair").has(k, after_same("qualified_name", "pair")).emit(k)

QUERY = query(arm0())
