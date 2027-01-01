DIRECTIVE = r"^(?:(?P<same>markdownlint-disable-line)|(?P<next>markdownlint-disable-next-line)|(?P<disable>markdownlint-disable(?:-file)?)|(?P<enable>markdownlint-enable(?:-file)?))(?:\s+(?P<list>[a-zA-Z0-9_-]+(?:\s+[a-zA-Z0-9_-]+)*))?\s*$"
ENTRY = r"(?:^|\s+)(?P<name>[a-zA-Z0-9_-]+)"

def suppress(rules):
    return suppress_comments(rules, DIRECTIVE, ENTRY)

def audit(rules):
    return audit_comments(rules, DIRECTIVE, ENTRY)
