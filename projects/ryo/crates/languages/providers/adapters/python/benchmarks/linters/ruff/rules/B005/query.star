load("python/ruff/noqa-directives.star", "suppress")

def arm0():
    arg = child("constant")
    return select.ast("call").has(
        field("func", "attribute").has(field("attr", "identifier", text = ["strip", "lstrip", "rstrip"])),
        child("call-arguments").has(
            arg.has(contains("string", matches = not_(r"^(?i)(?:b|rb|br)"))).no(before(not_("keyword"))),
        ),
    ).has(arg.field_index.is_(0), distinct_matches(arg.string_decoded, r"(?s).").is_(lt(char_len(arg.string_decoded))))

QUERY = query(
    arm0(),
    suppress = suppress(["B005"]),
)
