"""Stable decision numbers in index order, including the retired slot."""
FOLDERS = ["domain/table", "domain/tree", "domain/symbols", "domain/relations", "domain/operators", "domain/ryoql",
           "domain/plan", "domain/programs", "application/screen", "application/execute", "application/project",
           "outbound/language", "outbound/store", "outbound/cache", "outbound/corpus", "outbound/scheduler",
           "inbound/lint", "inbound/validate", "inbound/describe", "edges/sdk", "edges/cli", "languages", "benchmarks",
           "domain/measure", "outbound/profile"]
ACTIVE = tuple(folder for folder in FOLDERS if folder != "inbound/describe")
