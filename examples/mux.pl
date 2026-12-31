% 2-to-1 mux. gate(mux, Sel, Low, High, Y) means Y = Sel ? High : Low.
:- module(mux2).
:- query(mux2(sel, low, high, y)).

mux2(Sel, Low, High, Y) :-
    port(Sel, input, 1),
    port(Low, input, 1),
    port(High, input, 1),
    port(Y, output, 1),
    gate(mux, Sel, Low, High, Y).
