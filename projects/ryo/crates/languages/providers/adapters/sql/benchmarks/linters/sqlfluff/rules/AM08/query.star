load("sql/sqlfluff/sqlfluff-directives.star", "suppress")

QUERY = query(
    select.ast("join").has(child("keyword", matches = r"(?i)^join$")).no(child("keyword", matches = r"(?i)^(cross|natural)$"), field("constraint", ["join-on", "join-using"])),
    suppress = suppress(["AM08"]),
)
