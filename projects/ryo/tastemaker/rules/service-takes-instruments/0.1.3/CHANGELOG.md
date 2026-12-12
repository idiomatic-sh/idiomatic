# service-takes-instruments

## 0.1.3

Recognize a borrowed instrument parameter when its generic has an Instruments bound on the same implementation.

## 0.1.2

Drop legacy hardcoded `*LintPorts<E>` and `*ValidatePorts<I>` strings from direct kit parameter matching.

## 0.1.1

Allow Form B `*Parts<E>` constructor structs (including struct-pattern destructuring parameters `fn new(WorkParts { ... }: WorkParts<E>) -> Self`) when the `*Parts` struct declared in the same file holds an `I`, `K`, or `*::Instruments` collaborator field.

## 0.1.0

Initial version.
