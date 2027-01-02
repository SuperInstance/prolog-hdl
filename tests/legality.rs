//! Netlists that Icarus accepts and that still cannot be one sound synchronous module.

use prolog_hdl::{check, check_with, compile, compile_with, Budget, Rules};

fn build(goals: &str) -> Result<String, String> {
    let source = format!(":- module(m).\n:- query(build).\nbuild :-\n    {goals}.\n");
    compile(&source, None, Budget::default()).map(|c| c.verilog)
}

#[track_caller]
fn refused(goals: &str, expected: &str) {
    assert_eq!(build(goals).unwrap_err(), expected);
}

#[track_caller]
fn legal(goals: &str) {
    build(goals).unwrap();
}

#[test]
fn a_gate_that_feeds_itself_is_refused() {
    refused(
        "port(y, output, 1), gate(not, y, y)",
        "combinational loop: y -> y",
    );
    refused(
        "port(a, input, 1), port(y, output, 1), gate(and, a, y, y)",
        "combinational loop: y -> y",
    );
}

/// The message names the loop in the direction the signal flows, and nothing downstream of it.
#[test]
fn a_loop_through_several_gates_is_refused_by_name() {
    refused(
        "port(s, input, 1), port(y, output, 1),
         gate(not, p, q), gate(mux, s, q, s, r), gate(or, r, s, p), gate(not, p, y)",
        "combinational loop: p -> q -> r -> p",
    );
}

/// Gates around the loop must neither hide it nor be named as part of it.
#[test]
fn only_the_loop_is_named_when_other_gates_surround_it() {
    refused(
        "port(s, input, 1), port(a, output, 1),
         gate(not, s, u), gate(not, u, v), gate(and, v, p, p), gate(not, p, a)",
        "combinational loop: p -> p",
    );
}

#[test]
fn a_loop_through_a_register_is_legal() {
    legal(
        "port(clk, input, 1), port(q, output, 1),
         gate(not, q, next), reg(next, q, clk)",
    );
}

#[test]
fn gates_that_share_inputs_are_not_a_loop() {
    legal(
        "port(a, input, 1), port(y, output, 1),
         gate(not, a, l), gate(or, a, l, r), gate(and, l, r, y)",
    );
}

#[test]
fn a_deep_chain_of_gates_is_legal() {
    let mut goals = String::from("port(n0, input, 1), port(n900, output, 1)");
    for i in 0..900 {
        goals += &format!(", gate(not, n{i}, n{})", i + 1);
    }
    legal(&goals);
}

#[test]
fn a_wide_port_is_refused_even_when_nothing_uses_it() {
    refused(
        "port(a, input, 1), port(wide, input, 8), port(y, output, 1), gate(not, a, y)",
        "port wide has width 8",
    );
}

#[test]
fn a_clock_made_by_a_gate_is_refused() {
    refused(
        "port(d, input, 1), port(q, output, 1), gate(not, d, clk), reg(d, q, clk)",
        "clock clk is driven by a gate",
    );
}

#[test]
fn a_clock_made_by_a_register_is_legal() {
    legal(
        "port(clk, input, 1), port(q, output, 1),
         gate(not, half, n), reg(n, half, clk), gate(not, q, m), reg(m, q, half)",
    );
}

#[test]
fn a_clock_declared_as_an_output_is_refused() {
    refused(
        "port(d, input, 1), port(clk, output, 1), port(q, output, 1),
         gate(not, d, clk), reg(d, q, clk)",
        "clock clk is an output port",
    );
}

#[test]
fn a_reset_declared_as_an_output_is_refused() {
    refused(
        "port(d, input, 1), port(clk, input, 1), port(rst, output, 1), port(q, output, 1),
         gate(not, d, rst), reg(d, q, clk, rst)",
        "reset rst is an output port",
    );
}

/// Reset is sampled on the clock like any other input, so a gate may make it.
#[test]
fn a_reset_made_by_a_gate_is_legal() {
    legal(
        "port(d, input, 1), port(clk, input, 1), port(run, input, 1), port(q, output, 1),
         gate(not, run, rst), reg(d, q, clk, rst)",
    );
}

#[test]
fn a_module_with_no_output_is_refused() {
    refused("port(a, input, 1)", "module m has no output port");
}

const GATED: &str = ":- module(m).\n:- query(build).\nbuild :-
    port(clk, input, 1), port(en, input, 1), port(d, input, 1), port(q, output, 1),
    gate(and, clk, en, gclk), reg(d, q, gclk).\n";

#[test]
fn a_gated_clock_is_legal_only_when_asked_for() {
    let allow = Rules {
        allow_gated_clocks: true,
    };
    let refused = compile_with(GATED, None, Budget::default(), Rules::default());
    assert_eq!(refused.unwrap_err(), "clock gclk is driven by a gate");
    let built = compile_with(GATED, None, Budget::default(), allow).unwrap();
    assert!(built.verilog.contains("posedge gclk"), "{}", built.verilog);
    assert!(check(&built.design).is_err());
    assert!(check_with(&built.design, allow).is_ok());
}

#[test]
fn allowing_gated_clocks_allows_nothing_else() {
    let allow = Rules {
        allow_gated_clocks: true,
    };
    let source = GATED.replace("gate(and, clk, en, gclk)", "gate(and, gclk, en, gclk)");
    let err = compile_with(&source, None, Budget::default(), allow).unwrap_err();
    assert_eq!(err, "combinational loop: gclk -> gclk");
    let source = GATED.replace(
        "port(d, input, 1)",
        "port(d, input, 1), port(gclk, output, 1)",
    );
    let err = compile_with(&source, None, Budget::default(), allow).unwrap_err();
    assert_eq!(err, "clock gclk is an output port");
}

#[test]
fn the_command_takes_the_option() {
    let file = std::env::temp_dir().join(format!("prolog-hdl-gated-{}.pl", std::process::id()));
    std::fs::write(&file, GATED).unwrap();
    let run = |extra: &[&str]| {
        std::process::Command::new(env!("CARGO_BIN_EXE_prolog-hdl"))
            .arg("compile")
            .arg(&file)
            .args(extra)
            .output()
            .unwrap()
    };
    let (plain, allowed) = (run(&[]), run(&["--allow-gated-clocks"]));
    std::fs::remove_file(&file).unwrap();
    assert!(!plain.status.success());
    assert!(allowed.status.success());
}
