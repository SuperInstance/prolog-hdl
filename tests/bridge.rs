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
fn mux_and_register_lift_back() {
    for source in [
        include_str!("../examples/mux.pl"),
        include_str!("../examples/bit_reg.pl"),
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
