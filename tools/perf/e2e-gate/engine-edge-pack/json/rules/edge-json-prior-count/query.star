s = field("value", "string", string_decoded = not_(""))

QUERY = query(
    select.ast("member", static_name = "description")
        .has(s, prior_count_in_file(s.string_decoded).is_(gt(0)))
        .emit(s)
)
