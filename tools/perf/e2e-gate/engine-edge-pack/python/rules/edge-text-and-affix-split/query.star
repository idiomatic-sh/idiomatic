n = select.ast("name")

QUERY = query([
    select.ast("name", text = ["rare_exact_alpha", "rare_exact_beta", "rare_exact_gamma"]),
    select.ast("name", starts_with = "rare_pfx_", ends_with = "_sfx"),
    n.has(n.static_name.matches(r"(?i)^rare_prefix_")),
])
