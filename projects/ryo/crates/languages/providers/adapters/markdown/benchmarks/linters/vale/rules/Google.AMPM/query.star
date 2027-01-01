load("markdown/vale/directives.star", "suppress")

QUERY = query(
    select.ast("text-span", capture = r"(\d{1,2}[AP]M\b|\d{1,2} ?[ap]m\b|\d{1,2} ?[aApP]\.[mM]\.)"),
    suppress = suppress(["Google.AMPM"]),
)
