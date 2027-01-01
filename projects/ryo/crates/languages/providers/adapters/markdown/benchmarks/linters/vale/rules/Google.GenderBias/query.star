load("markdown/vale/directives.star", "suppress")

QUERY = query(
    select.ast("text-span", capture = r"((?i)\b(?:alumna|alumnus|alumnae|alumni|air(?:m[ae]n|wom[ae]n)|anchor(?:m[ae]n|wom[ae]n)|authoress|camera(?:m[ae]n|wom[ae]n)|door(?:m[ae]|wom[ae]n)|draft(?:m[ae]n|wom[ae]n)|fire(?:m[ae]n|wom[ae]n)|fisher(?:m[ae]n|wom[ae]n)|fresh(?:m[ae]n|wom[ae]n)|garbage(?:m[ae]n|wom[ae]n)|lady lawyer|ladylike|mail(?:m[ae]n|wom[ae]n)|man and wife|man enough|mankind|manmade|manpower|middle(?:m[ae]n|wom[ae]n)|news(?:m[ae]n|wom[ae]n)|ombuds(?:man|woman)|oneupmanship|poetess|police(?:m[ae]n|wom[ae]n)|repair(?:m[ae]n|wom[ae]n)|sales(?:m[ae]n|wom[ae]n)|service(?:m[ae]n|wom[ae]n)|steward(?:ess)?|tribes(?:m[ae]n|wom[ae]n)|waitress|woman doctor|woman scientists?|work(?:m[ae]n|wom[ae]n))\b)"),
    suppress = suppress(["Google.GenderBias"]),
)
