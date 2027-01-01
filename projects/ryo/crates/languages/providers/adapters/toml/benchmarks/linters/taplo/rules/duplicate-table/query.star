def arm0():
    k = field("key", "key")
    return select.ast("table").has(k, after_same("qualified_name", "table")).emit(k)

QUERY = query(arm0())
