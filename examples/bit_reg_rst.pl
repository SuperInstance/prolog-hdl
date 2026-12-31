% One rising-edge register with a synchronous active-high reset.
% On the rising clock, rst = 1 drives q to 0. Reset does not change q
% between clock edges. After rst returns to 0, the next rising clock
% captures d.
:- module(bit_reg_rst).
:- query(bit_reg_rst(d, q, clk, rst)).

bit_reg_rst(D, Q, Clk, Rst) :-
    port(D, input, 1),
    port(Clk, input, 1),
    port(Rst, input, 1),
    port(Q, output, 1),
    reg(D, Q, Clk, Rst).
