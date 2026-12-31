% One rising-edge register.
:- module(bit_reg).
:- query(bit_reg(d, q, clk)).

bit_reg(D, Q, Clk) :-
    port(D, input, 1),
    port(Clk, input, 1),
    port(Q, output, 1),
    reg(D, Q, Clk).
