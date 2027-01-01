load("markdown/vale/directives.star", "suppress")

QUERY = query(
    select.contents(capture = r"(\b[Aa]n?\s+`?\.[A-Za-z0-9]{1,5}`?\s+files?\b)"),
    suppress = suppress(["Google.FileTypes"]),
)
