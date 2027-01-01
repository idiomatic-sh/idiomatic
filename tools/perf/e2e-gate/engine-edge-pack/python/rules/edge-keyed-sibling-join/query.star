k1 = field("keys", ["constant", "tuple"])
k2 = field("keys", ["constant", "tuple"], start = gt(k1.start), expression_key = k1.expression_key)

QUERY = query(
    select.ast("dict")
        .count(field("keys"), gt(1))
        .has(k1, k2)
        .emit(k2)
)
