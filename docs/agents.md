# prolog-hdl agent contract

## Call

- CLI: `prolog-hdl compile FILE [--query GOAL] [--out FILE] [--proof FILE] [--steps N] [--depth N]`
- CLI: `prolog-hdl lift FILE`
- `--steps N` and `--depth N` set the search budget. Omitted flags keep 10,000 steps and depth 64. A missing or non-integer value exits 2.
- Library: `compile(source, query, budget) -> Result<Compiled, String>`
- Library: `lift(verilog) -> Result<Design, String>`
- Library: `facts(&design) -> String`
- `reg(D, Q, Clk)` is a rising-edge register with no reset.
- `reg(D, Q, Clk, Reset)` is a rising-edge register with a synchronous active-high reset. On `posedge Clk`, Reset = 1 drives Q to 0. Reset is scalar.

## Success

`Compiled` contains `design`, `verilog`, and `proof` text. Each hardware statement in the Verilog carries a proof hash comment. The half-adder compile of `examples/half_adder.pl` ends at tip `52199d50d7b30e404e088c6c3de3270b26ae797d82830e28f2677bbb8ff5bb34`. That tip is a derivation record.

## Failure

| Error text | Meaning |
|---|---|
| `query derived no hardware` | the query succeeded as logic and produced no port, gate, or register |
| `query failed: ...; failing subgoal: ...` | the query did not succeed; the failing subgoal is named with variables replaced by the values already bound |
| budget exhausted | the search hit the step or depth limit |
| lift error | the text is outside the emitted subset |
| `duplicate port ...` | the same port name is declared twice |
| `wire ... has two drivers` | two gates, a gate and a register, or a `reg/4` and a gate, drive one wire |
| `output ... has no driver` | an output port has no gate or register driver |
| `pin ... has width ...` | a gate or register pin, including a `reg/4` reset pin, has width other than 1 |
| `pin ... is not a port or a driven internal wire` | a gate or register pin, including a `reg/4` reset pin, names a missing net |
| `input ... is driven by a gate or register` | a gate or register drives an input port |
| `combinational loop: a -> b -> a` | the named wires form a loop of gates with no register in it |
| `clock ... is driven by a gate` | a register's clock is a gate output; `--allow-gated-clocks` accepts it |
| `clock ... is an output port` | a register's clock is declared as an output |
| `reset ... is an output port` | a `reg/4` reset is declared as an output |
| `port ... has width ...` | a port no gate or register uses has width other than 1 |
| `module ... has no output port` | the module declares no output |
| `module name ... is a Verilog reserved identifier` | the module name, including the default `design`, is reserved |
| `name ... is a Verilog reserved identifier` | a port or net name is a Verilog reserved identifier, or `logic` |

## Invariants

- Builtins succeed only with ground arguments.
- Search is first success.
- After derive, `compile` refuses an illegal scalar netlist and writes no Verilog.
- A Verilog reserved identifier is refused as a module name or as a net name. The default module name `design` is reserved. Icarus Verilog 12.0 also rejects `logic`, and that name is refused.
- The `reg/4` reset pin is checked the same way as D, Q, and Clk.
- `reg/3` still lowers to a register with no reset. `reg/4` lowers to a synchronous active-high reset.
- A legal netlist is not a timing proof.
- The proof is a derivation record, not a safety certificate. The SHA-256 chain remains a derivation record.
- The half-adder tip `52199d50d7b30e404e088c6c3de3270b26ae797d82830e28f2677bbb8ff5bb34` is that derivation record.
- Prolog is not a RAG replacement. A fact lookup belongs in `closed-kb`.

## Out of scope

ISO Prolog, missing-fact diagnostics, OpenAPI or SQL lifting, bitstream generation, Quilt endpoint generation, and document retrieval. Prolog is not a RAG replacement. Use `closed-kb` when the job is a query over facts. Use `frozen-guard` when the job is an exhaustive Boolean check.

## Does not prove

The SHA-256 chain is a derivation record. A matching half-adder tip does not prove timing, safety, Icarus correctness, or that a board was wired to those port names. A legal netlist is not a timing proof. Icarus agreement is not a placed-and-routed timing report.
