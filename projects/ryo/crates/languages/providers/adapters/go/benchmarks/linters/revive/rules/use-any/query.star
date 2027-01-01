load("go/revive/revive-directives.star", "suppress")

QUERY = query(
    select.ast("interface-type").no(child()),
    suppress = suppress(["use-any"]),
)
