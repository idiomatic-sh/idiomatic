load("go/revive/revive-directives.star", "suppress")

def arm0():
    p = field("path", ["interpreted-string-literal", "raw-string-literal"])
    return select.ast("import-spec").has(p).has(prior_count_in_file(p.string_decoded).is_(gt(0)))

QUERY = query(
    arm0(),
    suppress = suppress(["duplicated-imports"]),
)
