# prolog-hdl guide

## The query derives hardware

A successful query is not a printed netlist. The engine runs the query, and every ground `port`, `gate`, or `reg` goal becomes one node. If the query succeeds and derives no hardware goal, `compile` returns an error. A knowledge-base question such as `parent(tom, bob)` belongs in `closed-kb`, not here.

## First success

Clauses are tried in source order. The first clause whose head unifies and whose body succeeds wins. A later clause is tried when a body fails. Write the hardware rules so the first success is the intended circuit. The battle around fact order matters more in `closed-kb`, which backtracks.

## Failed queries

When a query fails, `compile` names the failing subgoal. Variables in that subgoal are replaced by the values already bound. A rule body that cannot prove an inner ground goal reports that inner goal, not only the top query. Step-budget and depth-budget exhaustion stay separate errors and do not call the query false. A successful query that derives no `port`, `gate`, or `reg` still returns `query derived no hardware`. Parse errors stay parse errors.

## Proof chain

Each recorded step hashes:

```text
previous_hash | step | rule | goal
```

The seed string is `prolog-hdl`. The same source and query produce the same tip hash. A changed query can produce the same gates and a different chain, because the recorded goals differ.

The hash shows that this derivation record was produced. It does not show that the Verilog meets a timing limit, that Icarus is correct, or that a board was wired to those port names.

## Lift

`lift` accepts the module form this crate emits. It rebuilds ports, gates, and registers. It drops comments, so the proof hashes do not come back. `facts` writes the lifted nodes as Prolog facts. Rule names stay in the proof file.

A foreign line such as `assign y = a;` is outside the lifted subset.

## Simulation

On the Thor used to publish 0.1.0, Icarus Verilog 12.0 simulated:

- the half adder for all four input pairs
- the mux for all eight input combinations
- the register capturing `d` on the rising clock

Those simulations check the emitted modules. They are not a placed-and-routed timing report.

## Plugins

`LogicEngine` and `HdlBackend` are the plugin points. The built-in engine is the free function `derive`. No type in 0.1.0 implements `LogicEngine`. Scryer, `sv-parser`, and Quilt Verilog are not linked.
