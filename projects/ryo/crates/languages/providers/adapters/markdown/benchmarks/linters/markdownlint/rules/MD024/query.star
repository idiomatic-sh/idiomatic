load("markdown/markdownlint/directives.star", "suppress")

def arm0():
    h = select.ast("heading")
    return h.has(prior_count_in_file(h.static_name).is_(gt(0)))

QUERY = query(
    arm0(),
    suppress = suppress(["MD024", "no-duplicate-heading"]),
)
