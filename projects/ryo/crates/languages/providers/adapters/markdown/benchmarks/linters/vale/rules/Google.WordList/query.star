load("markdown/vale/directives.star", "suppress")

QUERY = query(
    select.ast("text-span", capture = r"(\b(?:Ajax|Android device|android|API explorer|authN|authZ|CLI|Cloud|Container Engine|Developers Console|Google accounts?|Googling|HTTPs|k8s|SHA1|url|World Wide Web)\b)"),
    suppress = suppress(["Google.WordList"]),
)
