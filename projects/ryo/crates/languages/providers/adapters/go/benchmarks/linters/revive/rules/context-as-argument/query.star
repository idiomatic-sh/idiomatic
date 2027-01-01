load("go/revive/revive-directives.star", "suppress")

def arm0():
    ctx_type = field("type", "qualified-type", qualified_name = "context.Context").has(
        field("name", "type-identifier", text = "Context")
    )
    first_non_ctx = child("parameter-declaration").no(ctx_type).first()
    p = child("parameter-declaration").has(
        field("type", "qualified-type", qualified_name = "context.Context").has(
            field("name", "type-identifier", text = "Context")
        )
    )
    return select.ast(["function-declaration", "method-declaration"]).has(
        field("parameters", "parameter-list").has(first_non_ctx, p)
    ).has(p.start.is_(gt(first_non_ctx.start))).emit(p)

QUERY = query(
    arm0(),
    suppress = suppress(["context-as-argument"]),
)
