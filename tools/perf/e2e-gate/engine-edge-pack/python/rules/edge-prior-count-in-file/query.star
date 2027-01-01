s = select.ast("constant", string_decoded = not_(""))

QUERY = query(
    s.has(prior_count_in_file(s.string_decoded).is_(gt(0)))
)
