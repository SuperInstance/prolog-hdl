# prolog-hdl agent contract

## Call

- CLI: `prolog-hdl compile FILE [--query GOAL] [--out FILE] [--proof FILE]`
- CLI: `prolog-hdl lift FILE`
- Library: `compile(source, query, budget) -> Result<Compiled, String>`
- Library: `lift(verilog) -> Result<Design, String>`
- Library: `facts(&design) -> String`

## Success

`Compiled` contains `design`, `verilog`, and `proof` text. Each hardware statement in the Verilog carries a proof hash comment.

## Failure

| Error text | Meaning |
|---|---|
| `query derived no hardware` | the query succeeded as logic and produced no port, gate, or register |
| `query failed: ...; failing subgoal: ...` | the query did not succeed; the failing subgoal is named with variables replaced by the values already bound |
| budget exhausted | the search hit the step or depth limit |
| lift error | the text is outside the emitted subset |

## Invariants

- Builtins succeed only with ground arguments.
- Search is first success.
- The proof is a derivation record, not a safety certificate.

## Out of scope

ISO Prolog, missing-fact diagnostics, OpenAPI or SQL lifting, bitstream generation, and Quilt endpoint generation. Use `closed-kb` when the job is a query over facts. Use `frozen-guard` when the job is an exhaustive Boolean check.
