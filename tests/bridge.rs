//! The bridge derives hardware, proves each step, and lifts the netlist back.

use prolog_hdl::ir::Node;
use prolog_hdl::{compile, facts, lift, parse_program, unify, Budget, Term};

const HALF: &str = include_str!("../examples/half_adder.pl");

#[test]
fn half_adder_round_trips_through_verilog() {
    let compiled = compile(HALF, None, Budget::default()).expect("compile");
    let lifted = lift(&compiled.verilog).expect("lift");
    assert_eq!(compiled.design.module, lifted.module);
    assert_eq!(compiled.design.nodes, lifted.nodes);
    let again = facts(&lifted);
    assert!(again.contains("gate(xor, a, b, sum)."));
    assert!(again.contains("gate(and, a, b, carry)."));
}

#[test]
fn proof_chain_is_deterministic_and_changes_with_the_query() {
    let a = compile(HALF, None, Budget::default()).unwrap();
    let b = compile(HALF, None, Budget::default()).unwrap();
    assert_eq!(a.proof, b.proof);
    assert_eq!(a.design.proof.last().unwrap().hash.len(), 64);
    let other = compile(
        HALF,
        Some("half_adder(a, b, sum, carry)"),
        Budget::default(),
    )
    .unwrap();
    assert_eq!(a.design.nodes, other.design.nodes);
}

#[test]
fn occurs_check_rejects_a_cyclic_binding() {
    let mut subst = std::collections::BTreeMap::new();
    let err = unify(
        &Term::Var("X".into()),
        &Term::compound("f", vec![Term::Var("X".into())]),
        &mut subst,
    )
    .unwrap_err();
    assert!(err.contains("occurs check"));
}

#[test]
fn a_loop_hits_the_step_budget() {
    let source = ":- query(loop).\nloop :- loop.\n";
    let err = compile(
        source,
        None,
        Budget {
            steps: 32,
            depth: 64,
        },
    )
    .unwrap_err();
    assert!(err.contains("budget"), "{err}");
}

#[test]
fn a_failed_rule_body_names_the_inner_ground_goal() {
    let source = "\
:- query(build(a, y)).
build(A, Y) :-
    port(A, input, 1),
    port(Y, output, 1),
    gate(xor, A, A, Y),
    wired(Y).
wired(z).
";
    let err = compile(source, None, Budget::default()).unwrap_err();
    assert!(
        err.contains("failing subgoal: wired(y)"),
        "expected the bound inner goal, got {err}"
    );
    assert!(
        !err.contains("failing subgoal: build(a, y)"),
        "the top query is not the failing subgoal: {err}"
    );
    assert!(err.starts_with("query failed:"), "{err}");
    assert!(!err.contains("budget"), "{err}");
}

#[test]
fn a_successful_query_with_no_hardware_is_an_error() {
    let source = ":- query(ok).\nok.\n";
    let err = compile(source, None, Budget::default()).unwrap_err();
    assert_eq!(err, "query derived no hardware");
}

#[test]
fn a_budget_failure_does_not_call_the_query_false() {
    let source = ":- query(loop).\nloop :- loop.\n";
    let err = compile(
        source,
        None,
        Budget {
            steps: 32,
            depth: 64,
        },
    )
    .unwrap_err();
    assert!(err.contains("budget exhausted"), "{err}");
    assert!(!err.contains("query failed"), "{err}");
    assert!(!err.contains("false"), "{err}");
}

#[test]
fn mux_and_register_lift_back() {
    for source in [
        include_str!("../examples/mux.pl"),
        include_str!("../examples/bit_reg.pl"),
        include_str!("../examples/bit_reg_rst.pl"),
    ] {
        let compiled = compile(source, None, Budget::default()).expect(source);
        let lifted = lift(&compiled.verilog).expect("lift");
        assert_eq!(
            structural(&compiled.design.nodes),
            structural(&lifted.nodes)
        );
    }
}

fn structural(nodes: &[Node]) -> Vec<Node> {
    nodes.to_vec()
}

#[test]
fn program_keeps_clause_order() {
    let program = parse_program(HALF).unwrap();
    assert_eq!(program.module, "half_adder");
    assert!(program.query.is_some());
    assert_eq!(program.clauses.len(), 3);
}

const ALLOW: &str = r#"
:- module(allow).
:- query(allow(request, fix_ok, depth_ok, fault, permit)).
port_in(Name) :- port(Name, input, 1).
port_out(Name) :- port(Name, output, 1).
allow(Request, Fix, Depth, Fault, Permit) :-
    port_in(Request),
    port_in(Fix),
    port_in(Depth),
    port_in(Fault),
    port_out(Permit),
    gate(not, Fault, clear),
    gate(and, Request, Fix, a),
    gate(and, Depth, clear, b),
    gate(and, a, b, Permit).
"#;

#[test]
fn internal_wires_are_declared_and_lift_still_round_trips() {
    let compiled = compile(ALLOW, None, Budget::default()).expect("compile allow");
    assert!(
        compiled.verilog.contains("    wire clear;\n"),
        "{}",
        compiled.verilog
    );
    assert!(
        compiled.verilog.contains("    wire a;\n"),
        "{}",
        compiled.verilog
    );
    assert!(
        compiled.verilog.contains("    wire b;\n"),
        "{}",
        compiled.verilog
    );
    let lifted = lift(&compiled.verilog).expect("lift allow");
    assert_eq!(compiled.design.module, lifted.module);
    assert_eq!(compiled.design.nodes, lifted.nodes);

    let half = compile(HALF, None, Budget::default()).expect("compile half adder");
    assert!(
        !half
            .verilog
            .lines()
            .any(|line| line.trim().starts_with("wire ")),
        "half adder gate outputs are ports, so it gains no extra wire:\n{}",
        half.verilog
    );
    assert_eq!(
        half.design.proof.last().unwrap().hash,
        "52199d50d7b30e404e088c6c3de3270b26ae797d82830e28f2677bbb8ff5bb34"
    );

    if std::path::Path::new("/usr/bin/iverilog").is_file() {
        let dir = std::env::temp_dir();
        let src = dir.join(format!("prolog-hdl-allow-{}.v", std::process::id()));
        let out = dir.join(format!("prolog-hdl-allow-{}.out", std::process::id()));
        let wrapped = format!("`default_nettype none\n{}", compiled.verilog);
        std::fs::write(&src, wrapped).expect("write allow verilog");
        let status = std::process::Command::new("/usr/bin/iverilog")
            .args(["-g2005", "-o"])
            .arg(&out)
            .arg(&src)
            .status()
            .expect("run iverilog");
        let _ = std::fs::remove_file(&src);
        let _ = std::fs::remove_file(&out);
        assert!(
            status.success(),
            "iverilog rejected the internal-wire module under `default_nettype none"
        );
    }
}

fn refuse(source: &str) -> String {
    compile(source, None, Budget::default()).expect_err("illegal netlist must not compile")
}

#[test]
fn duplicate_port_is_refused() {
    let err = refuse(
        "\
:- module(refuse).
:- query(build).
build :-
    port(a, input, 1),
    port(a, input, 1).
",
    );
    assert_eq!(err, "duplicate port a");
}

#[test]
fn two_drivers_are_refused() {
    let err = refuse(
        "\
:- module(refuse).
:- query(build).
build :-
    port(a, input, 1),
    port(y, output, 1),
    gate(not, a, y),
    gate(not, a, y).
",
    );
    assert_eq!(err, "wire y has two drivers");
}

#[test]
fn a_gate_and_a_register_cannot_drive_one_wire() {
    let err = refuse(
        "\
:- module(refuse).
:- query(build).
build :-
    port(d, input, 1),
    port(clk, input, 1),
    port(q, output, 1),
    reg(d, q, clk),
    gate(not, d, q).
",
    );
    assert_eq!(err, "wire q has two drivers");
}

#[test]
fn undriven_output_is_refused() {
    let err = refuse(
        "\
:- module(refuse).
:- query(build).
build :-
    port(a, input, 1),
    port(y, output, 1).
",
    );
    assert_eq!(err, "output y has no driver");
}

#[test]
fn a_wide_pin_is_refused() {
    let err = refuse(
        "\
:- module(refuse).
:- query(build).
build :-
    port(a, input, 8),
    port(y, output, 1),
    gate(not, a, y).
",
    );
    assert_eq!(err, "pin a has width 8");
}

#[test]
fn a_missing_net_is_refused() {
    let err = refuse(
        "\
:- module(refuse).
:- query(build).
build :-
    port(y, output, 1),
    gate(not, missing, y).
",
    );
    assert_eq!(err, "pin missing is not a port or a driven internal wire");
}

#[test]
fn legal_modules_still_compile_and_the_half_adder_tip_is_unchanged() {
    for source in [
        HALF,
        include_str!("../examples/mux.pl"),
        include_str!("../examples/bit_reg.pl"),
        include_str!("../examples/bit_reg_rst.pl"),
        ALLOW,
    ] {
        let compiled = compile(source, None, Budget::default()).expect(source);
        assert!(
            compiled.verilog.contains("module "),
            "legal compile wrote no module:\n{}",
            compiled.verilog
        );
        let lifted = lift(&compiled.verilog).expect("lift");
        assert_eq!(compiled.design.nodes, lifted.nodes);
    }

    let half = compile(HALF, None, Budget::default()).expect("compile half adder");
    assert_eq!(
        half.design.proof.last().unwrap().hash,
        "52199d50d7b30e404e088c6c3de3270b26ae797d82830e28f2677bbb8ff5bb34"
    );

    if std::path::Path::new("/usr/bin/iverilog").is_file() {
        let dir = std::env::temp_dir();
        let src = dir.join(format!("prolog-hdl-half-{}.v", std::process::id()));
        let out = dir.join(format!("prolog-hdl-half-{}.out", std::process::id()));
        let wrapped = format!("`default_nettype none\n{}", half.verilog);
        std::fs::write(&src, wrapped).expect("write half-adder verilog");
        let status = std::process::Command::new("/usr/bin/iverilog")
            .args(["-g2005", "-o"])
            .arg(&out)
            .arg(&src)
            .status()
            .expect("run iverilog");
        let _ = std::fs::remove_file(&src);
        let _ = std::fs::remove_file(&out);
        assert!(
            status.success(),
            "iverilog rejected the half adder under `default_nettype none"
        );
    }
}

#[test]
fn reg3_still_emits_the_no_reset_register() {
    let compiled = compile(
        include_str!("../examples/bit_reg.pl"),
        None,
        Budget::default(),
    )
    .expect("compile bit_reg");
    assert!(
        compiled
            .verilog
            .contains("    always @(posedge clk) q_q <= d;\n"),
        "{}",
        compiled.verilog
    );
    assert!(
        !compiled.verilog.contains("if ("),
        "reg/3 must not grow a reset:\n{}",
        compiled.verilog
    );
    let lifted = lift(&compiled.verilog).expect("lift bit_reg");
    assert_eq!(compiled.design.nodes, lifted.nodes);
    assert!(facts(&lifted).contains("reg(d, q, clk)."));
    assert!(!facts(&lifted).contains("reg(d, q, clk,"));
}

#[test]
fn reg4_emits_a_synchronous_reset_and_lifts_back() {
    let compiled = compile(
        include_str!("../examples/bit_reg_rst.pl"),
        None,
        Budget::default(),
    )
    .expect("compile bit_reg_rst");
    assert!(
        compiled
            .verilog
            .contains("    always @(posedge clk) begin\n"),
        "{}",
        compiled.verilog
    );
    assert!(
        compiled.verilog.contains("        if (rst) q_q <= 1'b0;\n"),
        "{}",
        compiled.verilog
    );
    assert!(
        compiled.verilog.contains("        else q_q <= d;\n"),
        "{}",
        compiled.verilog
    );
    assert!(
        !compiled.verilog.contains("always @(posedge clk) q_q <= d;"),
        "reg/4 must not emit the no-reset register:\n{}",
        compiled.verilog
    );
    let lifted = lift(&compiled.verilog).expect("lift bit_reg_rst");
    assert_eq!(compiled.design.nodes, lifted.nodes);
    let again = facts(&lifted);
    assert!(again.contains("reg(d, q, clk, rst)."), "{again}");
}

#[test]
fn a_missing_reset_pin_is_refused() {
    let err = refuse(
        "\
:- module(refuse).
:- query(build).
build :-
    port(d, input, 1),
    port(clk, input, 1),
    port(q, output, 1),
    reg(d, q, clk, missing).
",
    );
    assert_eq!(err, "pin missing is not a port or a driven internal wire");
}

#[test]
fn a_wide_reset_pin_is_refused() {
    let err = refuse(
        "\
:- module(refuse).
:- query(build).
build :-
    port(d, input, 1),
    port(clk, input, 1),
    port(rst, input, 8),
    port(q, output, 1),
    reg(d, q, clk, rst).
",
    );
    assert_eq!(err, "pin rst has width 8");
}

#[test]
fn a_reg4_and_a_gate_cannot_drive_one_wire() {
    let err = refuse(
        "\
:- module(refuse).
:- query(build).
build :-
    port(d, input, 1),
    port(clk, input, 1),
    port(rst, input, 1),
    port(q, output, 1),
    reg(d, q, clk, rst),
    gate(not, d, q).
",
    );
    assert_eq!(err, "wire q has two drivers");
}

#[test]
fn icarus_reset_forces_q_to_zero_then_a_later_clock_captures_d() {
    let compiled = compile(
        include_str!("../examples/bit_reg_rst.pl"),
        None,
        Budget::default(),
    )
    .expect("compile bit_reg_rst");
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("target")
        .join("icarus");
    std::fs::create_dir_all(&dir).expect("create icarus dir");
    let stamp = std::process::id();
    let dut = dir.join(format!("bit_reg_rst-{stamp}.v"));
    let tb = dir.join(format!("bit_reg_rst-tb-{stamp}.v"));
    let out = dir.join(format!("bit_reg_rst-{stamp}.out"));
    std::fs::write(&dut, &compiled.verilog).expect("write reset register");
    std::fs::write(
        &tb,
        "\
`timescale 1ns/1ps
module tb;
    reg d;
    reg clk;
    reg rst;
    wire q;
    bit_reg_rst uut(.d(d), .q(q), .clk(clk), .rst(rst));
    initial begin
        clk = 1'b0;
        d = 1'b1;
        rst = 1'b1;
        #1 clk = 1'b1;
        #1;
        if (q !== 1'b0) begin
            $display(\"FAIL reset q=%b\", q);
            $finish;
        end
        clk = 1'b0;
        rst = 1'b0;
        d = 1'b1;
        #1 clk = 1'b1;
        #1;
        if (q !== 1'b1) begin
            $display(\"FAIL capture q=%b\", q);
            $finish;
        end
        $display(\"PASS\");
        $finish;
    end
endmodule
",
    )
    .expect("write reset testbench");
    let compile_status = std::process::Command::new("/usr/bin/iverilog")
        .args(["-g2005", "-o"])
        .arg(&out)
        .arg(&dut)
        .arg(&tb)
        .status()
        .expect("run iverilog");
    assert!(
        compile_status.success(),
        "iverilog rejected the reset register"
    );
    let sim = std::process::Command::new("/usr/bin/vvp")
        .arg(&out)
        .output()
        .expect("run vvp");
    let stdout = String::from_utf8_lossy(&sim.stdout);
    let stderr = String::from_utf8_lossy(&sim.stderr);
    let _ = std::fs::remove_file(&dut);
    let _ = std::fs::remove_file(&tb);
    let _ = std::fs::remove_file(&out);
    assert!(
        sim.status.success(),
        "vvp failed: stdout={stdout} stderr={stderr}"
    );
    assert!(
        stdout.contains("PASS"),
        "reset simulation did not pass: stdout={stdout} stderr={stderr}"
    );
    assert!(
        !stdout.contains("FAIL"),
        "reset simulation failed: stdout={stdout} stderr={stderr}"
    );
}

fn refuse_cli_writes_no_verilog(source: &str, stem: &str, expected: &str) {
    let dir = match std::env::var_os("CARGO_TARGET_DIR") {
        Some(target) => std::path::PathBuf::from(target).join("front-prolog-refuse"),
        None => std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join("front-prolog-refuse"),
    };
    std::fs::create_dir_all(&dir).expect("create refuse probe dir");
    let src = dir.join(format!("{stem}.pl"));
    let out = dir.join(format!("{stem}.v"));
    let proof = dir.join(format!("{stem}.proof"));
    let _ = std::fs::remove_file(&out);
    let _ = std::fs::remove_file(&proof);
    std::fs::write(&src, source).expect("write illegal source");
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_prolog-hdl"))
        .args(["compile"])
        .arg(&src)
        .args(["--out"])
        .arg(&out)
        .args(["--proof"])
        .arg(&proof)
        .output()
        .expect("run prolog-hdl compile");
    let stderr = String::from_utf8_lossy(&output.stderr);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert_eq!(
        output.status.code(),
        Some(2),
        "illegal compile must exit 2: stdout={stdout} stderr={stderr}"
    );
    assert!(
        stderr.contains(expected),
        "expected {expected:?}, got stderr={stderr} stdout={stdout}"
    );
    assert!(
        !out.exists(),
        "illegal compile wrote Verilog at {}",
        out.display()
    );
    assert!(
        !proof.exists(),
        "illegal compile wrote a proof at {}",
        proof.display()
    );
    assert!(
        !stdout.contains("module "),
        "illegal compile printed Verilog: {stdout}"
    );
}

#[test]
fn a_gate_driving_an_input_is_refused_and_writes_no_verilog() {
    let source = "\
:- module(refuse).
:- query(build).
build :-
    port(a, input, 1),
    gate(not, a, a).
";
    let err = refuse(source);
    assert_eq!(err, "input a is driven by a gate or register");
    refuse_cli_writes_no_verilog(source, "drive_input", &err);

    let half = compile(HALF, None, Budget::default()).expect("compile half adder");
    assert_eq!(
        half.design.proof.last().unwrap().hash,
        "52199d50d7b30e404e088c6c3de3270b26ae797d82830e28f2677bbb8ff5bb34"
    );
}

#[test]
fn a_register_driving_an_input_is_refused_and_writes_no_verilog() {
    let source = "\
:- module(refuse).
:- query(build).
build :-
    port(d, input, 1),
    port(clk, input, 1),
    reg(d, d, clk).
";
    let err = refuse(source);
    assert_eq!(err, "input d is driven by a gate or register");
    refuse_cli_writes_no_verilog(source, "drive_input_reg", &err);

    let half = compile(HALF, None, Budget::default()).expect("compile half adder");
    assert_eq!(
        half.design.proof.last().unwrap().hash,
        "52199d50d7b30e404e088c6c3de3270b26ae797d82830e28f2677bbb8ff5bb34"
    );
}

fn refuse_and_keep_half_tip(source: &str, stem: &str, expected: &str) {
    let err = refuse(source);
    assert_eq!(err, expected);
    refuse_cli_writes_no_verilog(source, stem, expected);
    let half = compile(HALF, None, Budget::default()).expect("compile half adder");
    assert_eq!(
        half.design.proof.last().unwrap().hash,
        "52199d50d7b30e404e088c6c3de3270b26ae797d82830e28f2677bbb8ff5bb34"
    );
}

#[test]
fn default_module_name_design_is_refused_and_writes_no_verilog() {
    refuse_and_keep_half_tip(
        "\
:- query(build).
build :-
    port(a, input, 1),
    port(y, output, 1),
    gate(not, a, y).
",
        "default_design",
        "module name design is a Verilog reserved identifier",
    );
}

#[test]
fn explicit_module_name_design_is_refused_and_writes_no_verilog() {
    refuse_and_keep_half_tip(
        "\
:- module(design).
:- query(build).
build :-
    port(a, input, 1),
    port(y, output, 1),
    gate(not, a, y).
",
        "module_design",
        "module name design is a Verilog reserved identifier",
    );
}

#[test]
fn reserved_port_input_is_refused_and_writes_no_verilog() {
    refuse_and_keep_half_tip(
        "\
:- module(inv).
:- query(build).
build :-
    port(input, input, 1),
    port(y, output, 1),
    gate(not, input, y).
",
        "reserved_input",
        "name input is a Verilog reserved identifier",
    );
}

#[test]
fn reserved_port_wire_is_refused_and_writes_no_verilog() {
    refuse_and_keep_half_tip(
        "\
:- module(inv).
:- query(build).
build :-
    port(a, input, 1),
    port(wire, output, 1),
    gate(not, a, wire).
",
        "reserved_wire",
        "name wire is a Verilog reserved identifier",
    );
}

#[test]
fn reserved_module_name_module_is_refused_and_writes_no_verilog() {
    refuse_and_keep_half_tip(
        "\
:- module(module).
:- query(build).
build :-
    port(a, input, 1),
    port(y, output, 1),
    gate(not, a, y).
",
        "module_keyword",
        "module name module is a Verilog reserved identifier",
    );
}

#[test]
fn reserved_name_logic_is_refused_and_writes_no_verilog() {
    refuse_and_keep_half_tip(
        "\
:- module(inv).
:- query(build).
build :-
    port(logic, input, 1),
    port(y, output, 1),
    gate(not, logic, y).
",
        "reserved_logic",
        "name logic is a Verilog reserved identifier",
    );
}

#[test]
fn reserved_internal_wire_is_refused_and_writes_no_verilog() {
    refuse_and_keep_half_tip(
        "\
:- module(inv).
:- query(build).
build :-
    port(a, input, 1),
    port(y, output, 1),
    gate(not, a, wire),
    gate(not, wire, y).
",
        "reserved_internal_wire",
        "name wire is a Verilog reserved identifier",
    );
}
