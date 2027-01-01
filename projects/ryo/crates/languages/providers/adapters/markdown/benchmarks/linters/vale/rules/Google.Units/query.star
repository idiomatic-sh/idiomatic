load("markdown/vale/directives.star", "suppress")

QUERY = query(
    select.ast("text-span", capture = r"(\b\d+(?:B|kB|MB|GB|TB|ns|ms|min|h|d)\b|\b(?:\d{1,3}|\d{5,}|[03-9]\d{3}|1[0-8]\d{2}|2[1-9]\d{2})s\b)"),
    suppress = suppress(["Google.Units"]),
)
