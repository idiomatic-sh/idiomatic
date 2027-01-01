QUERY = query(
    [
        select.ast("basic-string", matches = r"(?:^|[^\\])(?:\\\\)*\\(?:e|x[0-9A-Fa-f]{2})"),
        select.ast("ml-basic-string", matches = r"(?:^|[^\\])(?:\\\\)*\\(?:e|x[0-9A-Fa-f]{2})"),
    ],
)
