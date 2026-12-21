---
name: prior-art-first
description: Search proven algorithms, libraries, tools, and frameworks before designing any non-trivial algorithm, data structure, or infrastructure component.
---

# Prior art first

Never reinvent a solved algorithm, data structure, protocol, or tool from first principles when a proven, textbook, or battle-tested solution already exists.

## Non-negotiable workflow

1. **Search before designing.** Before writing a plan, spike, or implementation for any non-trivial algorithm, index, query engine, parser, scheduler, or CI/dev tool, identify the established CS algorithms, papers, crates, libraries, or frameworks that solve the problem (for example: Leapfrog Triejoin / Free Join for multi-way sorted trie intersection, Discrimination Trees for shared pattern tries, Aho-Corasick for multi-literal prefiltering, Kani / libFuzzer for formal verification and fuzzing).
2. **Name the prior art explicitly.** Every design plan and proposal must state which proven algorithm, library, or framework it adopts — or give concrete, evidence-backed reasons why none of the candidates fit.
3. **Adopt the real algorithm, not a half-measure.** When adopting a proven algorithm or tool, preserve its core invariants and complexity guarantees end to end instead of bolting a stripped-down caricature onto conflicting legacy code.
4. **Concept-first boundaries.** Isolate every adopted library, tool, or framework behind a concept-named port and adapter (`outbound/<concept>/adapters/<tool>/`) so the core stays named after the concept while the implementation uses proven prior art.
