load("markdown/vale/directives.star", "suppress")

TABLE_HEADING_EXCEPTIONS = [
    "Azure",
    "CLI",
    "Cosmos",
    "Docker",
    "Emmet",
    "gRPC",
    "I",
    "Kubernetes",
    "Linux",
    "macOS",
    "Marketplace",
    "MongoDB",
    "REPL",
    "Studio",
    "TypeScript",
    "URLs",
    "Visual",
    "VS",
    "Windows",
    "JSON",
]

def arm0():
    t = select.ast("text-span", capture = r"\s+([A-Z][a-z]+)")
    c = ancestor("table-cell")
    return t.has(c.has(ancestor("table-head"))).has(t.text.is_(not_(TABLE_HEADING_EXCEPTIONS)), prior_count_in_file(c.start).is_(0)).emit(c)

QUERY = query(
    arm0(),
    suppress = suppress(["Google.TableHeadings"]),
)
