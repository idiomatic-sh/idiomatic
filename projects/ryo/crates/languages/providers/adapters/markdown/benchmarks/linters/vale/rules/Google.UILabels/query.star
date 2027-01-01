load("markdown/vale/directives.star", "suppress")

QUERY = query(
    select.contents(capture = r"(\b(?:[Cc]lick|[Tt]ap|[Pp]ress|[Ss]elect) the (?:\*\*[^*\n]+\*\*|\x22[^\x22\n]+\x22) button|\*\*[^*\n]+?\s?(?:\.\.\.|…)\*\*)"),
    suppress = suppress(["Google.UILabels"]),
)
