load("yaml/yamllint/yamllint-directives.star", "suppress")

QUERY = query(
    [
        select.ast("block-mapping-pair").no(field("value")),
        select.ast("flow-pair").no(field("value")),
        select.ast("block-sequence-item").no(child()),
    ],
    suppress = suppress(["empty-values"]),
)
