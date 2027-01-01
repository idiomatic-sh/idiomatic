load("markdown/vale/directives.star", "suppress")

QUERY = query(
    select.ast("text-span", capture = r"(?:^|[^\d.])(\(\d{3}\) ?\d{3}[-.‑ ]\d{4}\b|\+ \d{1,3}[-‑ ]\d{3}[-‑ ]\d{3}[-‑ ]\d{4}\b|\d{3}[. ]\d{3}[. ]\d{4})(?:$|\.(?:$|[^\d])|[^\d.])"),
    suppress = suppress(["Google.PhoneNumbers"]),
)
