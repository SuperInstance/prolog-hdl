# prolog-hdl guide

## The query derives hardware

A successful query is not a printed netlist. The engine runs the query, and every ground `port`, `gate`, or `reg` goal becomes one node. If the query succeeds and derives no hardware goal, `compile` returns an error. A knowledge-base question such as `parent(tom, bob)` belongs in `closed-kb`, not here. Prolog is not a RAG replacement.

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

The hash shows that this derivation record was produced. The SHA-256 chain remains a derivation record. It does not show that the Verilog meets a timing limit, that Icarus is correct, or that a board was wired to those port names. The half-adder compile of `examples/half_adder.pl` ends at tip `52199d50d7b30e404e088c6c3de3270b26ae797d82830e28f2677bbb8ff5bb34`. That tip is a derivation record.

## Legality

After a successful query, `compile` refuses an illegal scalar netlist and writes no Verilog. The refusals are a Verilog reserved identifier as the module name or as a net name, a repeated port name, two drivers on one wire, an output port with no gate or register driver, a gate or register pin whose width is not 1, and a pin that is neither a port nor a driven internal wire. It also refuses a loop made only of gates, a clock driven by a gate, a clock or reset declared as an output port, any port wider than 1, and a module with no output port. A loop through a register, a clock that comes from a register, and a reset made by a gate stay legal. A missing `:- module(Name).` defaults to `design`, which is reserved, so that compile is refused. Icarus Verilog 12.0 also rejects `logic` as an identifier, and that name is refused. The `reg/4` reset pin is checked with the other register pins. A `reg/4` and a gate must not both drive Q. The half adder, mux, one-bit register, reset register, and play `allow` module stay legal. A legal netlist is not a timing proof.

## Reset register

`reg(D, Q, Clk)` remains a rising-edge register with no reset. `reg(D, Q, Clk, Reset)` adds a scalar reset pin. The reset is synchronous and active-high: the emitted Verilog-2005 samples Reset only on `posedge Clk`. When Reset is 1 on that edge, Q becomes 0. When Reset is 0, Q captures D. Reset does not change Q between clock edges. `lift` recovers `reg/4` from that always block.

## Lift

`lift` accepts the module form this crate emits. It rebuilds ports, gates, `reg/3` registers, and `reg/4` reset registers, and it skips internal `wire` declarations. It drops comments, so the proof hashes do not come back. `facts` writes the lifted nodes as Prolog facts, including `reg(D, Q, Clk, Reset)` when the register has a reset. Rule names stay in the proof file.

A foreign line such as `assign y = a;` is outside the lifted subset.

## Simulation

On the Thor used to publish 0.1.0, Icarus Verilog 12.0 simulated:

- the half adder for all four input pairs
- the mux for all eight input combinations
- the register capturing `d` on the rising clock
- the reset register: a rising clock with reset high drives `q` to 0, and a later clock after reset is released captures `d`

Icarus Verilog 12.0 rejects `module design` and every Verilog-2005 reserved identifier used as a module or port name. It also rejects `logic`. Those names are refused before Verilog is written. Combinational loops, an unused input wider than 1, a clock or reset declared as an output, a combinational internal clock, and a module with only an input port were accepted by that Icarus, so they stay legal. A legal netlist is not a timing proof.

Those simulations check the emitted modules. They are not a placed-and-routed timing report. A legal netlist is not a timing proof.

## Plugins

`LogicEngine` and `HdlBackend` are the plugin points. The built-in engine is the free function `derive`. No type in 0.1.0 implements `LogicEngine`. Scryer, `sv-parser`, and Quilt Verilog are not linked.
