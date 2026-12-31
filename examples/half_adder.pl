% Half adder. The query derives four ports and two gates.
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
