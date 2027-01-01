load("python/ruff/noqa-directives.star", "suppress")

QUERY = query([
    select.ast("name", static_name = "unused_hit_var").suppress(suppress(["EDGE_SUPP"])),
    select.ast("compare")
        .has(field("comparators", "constant", text = "None"))
        .suppress(suppress(["E711"])),
])
