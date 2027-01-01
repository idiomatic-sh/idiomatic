lp = child("lpar").first()
rp = child("rpar").last()

QUERY = query(
    select.ast("tuple").has(
        lp,
        rp,
        between(lp, rp).matches(r"^\s*$"),
    )
)
