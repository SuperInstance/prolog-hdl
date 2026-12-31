# prolog-hdl

Derive a Verilog-2005 module from a bounded Prolog query. The query does
not print gates. It succeeds by deriving ground hardware goals, and each
of those goals becomes one netlist node and one proof step.

```sh
cargo run --release -- compile examples/half_adder.pl --out half_adder.v --proof half_adder.proof
cargo run --release -- lift half_adder.v
```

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
| `reg(D, Q, Clk)` | a rising-edge register |

A builtin succeeds only when every argument is ground. An unbound wire
is an error.

## What the proof is

Each successful rule and each hardware goal appends a step. The step hash
is SHA-256 of the previous hash, the step number, the rule, and the
ground goal. The same source and query produce the same chain. The
Verilog comment beside an `assign` is the hash of the goal that produced
that assign. `half_adder.proof` is the full chain.

This is an audit trail of the derivation. It is not a formal proof that
the Verilog meets a timing or safety property.

## What the logic engine accepts

Facts, rules, conjunction, atoms, integers, variables, and compounds.
Unification has an occurs check. Clauses are tried in source order, and
the first success wins. The default budget is 10,000 steps and depth 64.
A query such as `loop :- loop.` stops when the budget is exhausted.

Cut, lists, and operator syntax are outside this subset.

## Lifting

`lift` reads the module form this crate emits: ports, `assign` gates, and
the register triple `reg`, `always @(posedge ...)`, `assign`. It returns
the same nodes and can write them back as Prolog facts. It does not
recover the original rule names. Those stay in the proof file. A foreign
netlist needs a fuller parser.

## Where other engines plug in

The crate exposes two traits:

- `LogicEngine` — derive a `Design` from source and a query
- `HdlBackend` — emit text from a `Design`

The built-in engine and the Verilog-2005 backend implement those traits.
The next plugins, not linked in 0.1.0, are:

- Scryer Prolog, for ISO Prolog, CLP(B), and CLP(Z) behind `LogicEngine`
- `sv-parser`, for lifting a wider Verilog subset
- Quilt Verilog (`SuperInstance/quilt-verilog`), as a cell backend behind `HdlBackend`

RHDL 0.1.0 on crates.io is from 2023, so this crate emits Verilog-2005
directly.

## Limits

- One module per query
- Gate and register wires are 1-bit names. Port width is recorded and emitted, and the gates in 0.1.0 are scalar
- No clock-domain check, no timing, no bitstream
- Lift accepts the emitted subset

## License

MIT OR Apache-2.0.
