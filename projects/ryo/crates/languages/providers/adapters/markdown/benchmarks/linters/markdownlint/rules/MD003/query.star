load("markdown/markdownlint/directives.star", "suppress")

def arm0():
    first_tok = child(["atx-open", "setext-underline"])
    last_tok = child(["atx-open", "atx-close", "setext-underline"])
    is_setext = count_matches(first_tok.text, r"^[>\s]*[=-]")
    return select.ast("heading").has(first_tok.first(), last_tok.last()).has(
        first_in_file(is_setext).is_(not_(is_setext))
    )

def arm1():
    first_tok = child(["atx-open", "setext-underline"])
    last_tok = child(["atx-open", "atx-close", "setext-underline"])
    is_setext = count_matches(first_tok.text, r"^[>\s]*[=-]")
    span_diff = last_tok.start - first_tok.start
    return select.ast("heading").has(first_tok.first(), last_tok.last()).has(
        first_in_file(is_setext).is_(0),
        first_in_file(span_diff).is_(0),
        span_diff.is_(gt(first_in_file(span_diff))),
    )

def arm2():
    first_tok = child(["atx-open", "setext-underline"])
    last_tok = child(["atx-open", "atx-close", "setext-underline"])
    is_setext = count_matches(first_tok.text, r"^[>\s]*[=-]")
    span_diff = last_tok.start - first_tok.start
    return select.ast("heading").has(first_tok.first(), last_tok.last()).has(
        first_in_file(is_setext).is_(0),
        first_in_file(span_diff).is_(gt(0)),
        span_diff.is_(lt(first_in_file(span_diff))),
        (first_in_file(first_tok.start) + span_diff).is_(first_in_file(first_tok.start)),
    )

QUERY = query(
    [arm0(), arm1(), arm2()],
    suppress = suppress(["MD003", "heading-style"]),
)
