# prolog-hdl

Derive a Verilog-2005 module from a bounded Prolog query. The query does
not print gates. It succeeds by deriving ground hardware goals, and each
of those goals becomes one netlist node and one proof step.

## Install

```sh
cargo install prolog-hdl
```

Library name: `prolog_hdl`.

## Level 1 — compile the half adder

```sh
prolog-hdl compile examples/half_adder.pl --out half_adder.v --proof half_adder.proof
prolog-hdl lift half_adder.v
```

From a checkout:

```sh
cargo run --release -- compile examples/half_adder.pl --out half_adder.v --proof half_adder.proof
cargo run --release -- lift half_adder.v
```

`--steps N` and `--depth N` set the search budget. Omitted flags keep the
defaults of 10,000 steps and depth 64. A missing or non-integer value is a
usage error.

The half-adder query derives two ports pairs and two gates. On this Thor,
Icarus Verilog 12.0 simulated that module for all four input pairs and
the sum and carry matched `a ^ b` and `a & b`. The mux and the one-bit
register matched the same way.

## The source

```prolog
:- module(half_adder).
:- query(half_adder(a, b, sum, carry)).

port_in(Name) :- port(Name, input, 1).
port_out(Name) :- port(Name, output, 1).

half_adder(A, B, Sum, Carry) :-
    port_in(A),
    port_in(B),
    port_out(Sum),
    port_out(Carry),
    gate(xor, A, B, Sum),
    gate(and, A, B, Carry).
```

Hardware goals are builtins:

| goal | meaning |
|------|---------|
| `port(Name, input\|output, Width)` | a module port |
| `gate(and\|or\|xor, A, B, Y)` | a binary gate |
| `gate(not, A, Y)` | an inverter |
| `gate(mux, Sel, Low, High, Y)` | `Y = Sel ? High : Low` |
| `reg(D, Q, Clk)` | a rising-edge register with no reset |
| `reg(D, Q, Clk, Reset)` | a rising-edge register with a synchronous active-high reset; on the rising clock, Reset = 1 drives Q to 0 |

A builtin succeeds only when every argument is ground. An unbound wire
is an error.

After the query derives a design, `compile` checks that the scalar
netlist can be one module. It refuses, and writes no Verilog, when the
module name or a net name is a Verilog reserved identifier, the same
port name is declared twice, two gates or a gate and a register drive
one wire, an output port has no gate or register driver, a gate or
register pin has width other than 1, or a pin names a net that is
neither a port nor a driven internal wire. It also refuses a loop made
only of gates, a clock driven by a gate, a clock or reset declared as an
output port, any port wider than 1, and a module with no output port. A
loop through a register is legal, and so is a clock that comes from a
register or a reset made by a gate. `--allow-gated-clocks`, or `compile_with`
and `Rules`, accepts a clock driven by a gate. A source with no
`:- module(Name).` defaults to `design`, which is reserved, so that
compile is refused. Icarus Verilog 12.0 also rejects `logic` as an
identifier, so that name is refused too. The reset pin of `reg/4` is
checked the same way as D, Q, and Clk. A `reg/4` and a gate must not
both drive Q. A legal netlist is not a timing proof.

## What the proof is

Each successful rule and each hardware goal appends a step. The step hash
is SHA-256 of the previous hash, the step number, the rule, and the
ground goal. The same source and query produce the same chain. The
Verilog comment beside an `assign` is the hash of the goal that produced
that assign. `half_adder.proof` is the full chain.

This is an audit trail of the derivation. The SHA-256 chain remains a
derivation record. It is not a formal proof that the Verilog meets a
timing or safety property. A legal scalar netlist is not a timing proof.
The half-adder compile of `examples/half_adder.pl` ends at tip
`52199d50d7b30e404e088c6c3de3270b26ae797d82830e28f2677bbb8ff5bb34`.
That tip is a derivation record.

## What the logic engine accepts

Facts, rules, conjunction, atoms, integers, variables, and compounds.
Unification has an occurs check. Clauses are tried in source order, and
the first success wins. The default budget is 10,000 steps and depth 64.
The CLI flags `--steps N` and `--depth N` set those limits. A query such
as `loop :- loop.` stops when the budget is exhausted.
When a query fails, the error names the failing subgoal, with variables
replaced by the values already bound. Budget exhaustion, a failed query,
`query derived no hardware`, and a parse error stay distinct.

Cut, lists, and operator syntax are outside this subset.

## Lifting

After the port list, the emitter writes `wire name;` for every gate output
and register name that is not already a port. The half adder needs none of
those lines, because `sum` and `carry` are ports. Proof comments stay
beside the `assign` and register statements. Declaring wires does not
change the proof chain.

`reg/3` still emits `always @(posedge Clk) Q_q <= D;`. `reg/4` emits a
synchronous active-high reset. Reset is sampled only on the rising
clock. Between edges, Reset does not change Q. On that clock, Reset = 1
drives Q to 0; Reset = 0 captures D.

```verilog
always @(posedge clk) begin
    if (rst) q_q <= 1'b0;
    else q_q <= d;
end
```

`lift` reads the module form this crate emits: ports, internal `wire`
declarations, `assign` gates, the `reg/3` register triple, and the
`reg/4` reset always block. It skips the `wire` lines, returns the
same nodes, and can write them back as Prolog facts, including
`reg(D, Q, Clk, Reset)`. It does not recover the original rule names.
Those stay in the proof file. A foreign netlist needs a fuller parser.

## Where other engines plug in

The crate exposes two traits:

- `LogicEngine` — derive a `Design` from source and a query
- `HdlBackend` — emit text from a `Design`

The built-in engine is the free function `derive`. No type currently
implements `LogicEngine`. The Verilog-2005 backend `Verilog2005`
implements `HdlBackend`. The next plugins, not linked in 0.1.0, are:

- Scryer Prolog, for ISO Prolog, CLP(B), and CLP(Z) behind `LogicEngine`
- `sv-parser`, for lifting a wider Verilog subset
- Quilt Verilog (`SuperInstance/quilt-verilog`), as a cell backend behind `HdlBackend`

RHDL 0.1.0 on crates.io is from 2023, so this crate emits Verilog-2005
directly.

## Limits

- One module per query
- The crate refuses an illegal scalar netlist. Gate and register pins, including the `reg/4` reset pin, must be 1-bit names that are ports or driven internal wires. Port width is recorded and emitted. The module name and every net name must be a legal Verilog identifier. The default module name `design` is refused.
- `reg/4` reset is synchronous and active-high. It is not an asynchronous reset
- A legal netlist is not a timing proof. No clock-domain check, no timing, no bitstream
- Lift accepts the emitted subset

## Level 2 — call the library

```rust
use prolog_hdl::{compile, Budget};

let compiled = compile(source, None, Budget::default()).unwrap();
assert!(compiled.verilog.contains("module half_adder"));
```

`query` may be `None` when the source contains `:- query(...).`

## Level 3 — simulate before trusting the module

Emit the Verilog, then simulate the vectors that matter. For the half adder, that is all four input pairs. A matching simulation checks those vectors. It does not replace the proof file, and the proof file does not replace the simulation.

## Level 4 — choose a different crate for a different job

| Job | Crate |
|---|---|
| Lift GGA, DPT, DBT, or RMC sentences into facts | `nmea-lift` |
| Query facts and name a missing goal | `closed-kb` |
| Check a Boolean predicate on every encoding | `frozen-guard` |
| Hold an output low after a fault tick | `clock-step` |
| Pack a checked predicate into a table | `const-export` |
| Derive scalar Verilog from hardware goals | `prolog-hdl` |

These crates do not depend on each other. A caller passes text or Booleans from one to the next.

## For agents

1. Use this crate only when the query derives `port`, `gate`, or `reg`.
2. Keep the `.proof` file with the `.v` file.
3. Do not describe the hash chain as a timing or safety proof. A legal netlist is not a timing proof. The SHA-256 chain remains a derivation record.
4. If the query is a fact lookup, use `closed-kb`. Prolog is not a RAG replacement. This engine reports `query derived no hardware`, or `query failed` with the failing subgoal named.
5. Read [docs/guide.md](docs/guide.md) and [docs/agents.md](docs/agents.md).

## License

MIT OR Apache-2.0.

