load("html/html-validate/html-validate-directives.star", "suppress")

HEADING_TAGS = ["html:h1", "html:h2", "html:h3", "html:h4", "html:h5", "html:h6"]
SKIPPED_PAIRS = [
    "h1:h3", "h1:h4", "h1:h5", "h1:h6",
    "h2:h4", "h2:h5", "h2:h6",
    "h3:h5", "h3:h6",
    "h4:h6",
]

def heading_base():
    e = select.ast("element", qualified_name = HEADING_TAGS)
    return (
        e,
        e.no(
            ancestor("element", qualified_name = "html:dialog"),
            ancestor("element").has(
                field("attribute", "attribute", static_name = "role", string_decoded = ["dialog", "alertdialog"])
            ),
        ),
    )

def arm0():
    (e, base) = heading_base()
    return base.has(
        first_in_file(e.start).is_(e.start),
        concat(first_in_file(e.static_name), ":", e.static_name).is_(not_("h1:h1")),
    )

def arm1():
    (e, base) = heading_base()
    return base.has(
        prior_count_in_file(e.static_name).is_(gt(0)),
        concat(prev_in_file(e.static_name), ":", e.static_name).ends_with(":h1"),
    )

def arm2():
    (e, base) = heading_base()
    return base.has(
        concat(prev_in_file(e.static_name), ":", e.static_name).is_(SKIPPED_PAIRS)
    )

QUERY = query(
    [arm0(), arm1(), arm2()],
    suppress = suppress(["heading-level"]),
)
