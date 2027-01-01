load("markdown/vale/directives.star", "suppress")

QUERY = query(
    select.ast("text-span", capture = r"((?i)\b(?:are not|cannot|could not|did not|do not|does not|has not|have not|how is|is not|it is|should not|that is|they are|was not|we are|we have|were not|what is|when is|where is|will not)\b)"),
    suppress = suppress(["Google.Contractions"]),
)
