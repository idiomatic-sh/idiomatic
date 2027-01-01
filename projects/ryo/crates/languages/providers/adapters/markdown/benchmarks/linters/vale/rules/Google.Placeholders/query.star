load("markdown/vale/directives.star", "suppress")

QUERY = query(
    select.contents(capture = r"(\b(?:MY|YOUR)_[A-Z0-9]+(?:_[A-Z0-9]+)*\b)"),
    suppress = suppress(["Google.Placeholders"]),
)
