//! # prolog-hdl
//!
//! Derive a Verilog-2005 module from a bounded Prolog query.
//!
//! The query does not print Verilog. It succeeds by deriving ground
//! hardware goals: ports, gates, and registers. `reg/3` is a rising-edge
//! register with no reset. `reg/4` adds a synchronous active-high reset
//! that drives Q to 0 on the rising clock. Each of those goals
//! becomes one IR node and one proof step. The proof is a hash chain.
//! The Verilog carries the hash of the goal that produced each statement.
//! After derivation, a legality pass refuses an illegal scalar netlist
//! and writes no Verilog. Reserved Verilog identifiers are refused,
//! including the default module name `design`. A legal netlist is not a
//! timing proof. The SHA-256 chain remains a derivation record. The
//! emitted module can be lifted back into the same nodes and written out
//! as Prolog facts.
//!
//! ```
//! use prolog_hdl::{compile, Budget};
//!
//! let source = r#"
//!     :- module(half_adder).
//!     :- query(half_adder(a, b, sum, carry)).
//!     port_in(Name) :- port(Name, input, 1).
//!     port_out(Name) :- port(Name, output, 1).
//!     half_adder(A, B, Sum, Carry) :-
//!         port_in(A), port_in(B), port_out(Sum), port_out(Carry),
//!         gate(xor, A, B, Sum),
//!         gate(and, A, B, Carry).
//! "#;
//! let compiled = compile(source, None, Budget::default()).unwrap();
//! assert!(compiled.verilog.contains("assign sum = a ^ b;"));
//! assert!(compiled.verilog.contains("assign carry = a & b;"));
//! ```
//!
//! The logic engine in this crate is a deterministic subset: facts, rules,
//! unification with an occurs check, and a step budget. A later engine can
//! implement [`LogicEngine`] and feed the same IR. A later backend can
//! implement [`HdlBackend`]. Quilt Verilog, Scryer Prolog, and a fuller
//! SystemVerilog parser are those plugins. They are not linked here.

#![forbid(unsafe_code)]

mod legal;
mod lift;
mod logic;
mod lower;
mod parse;
mod sha256;
mod term;

pub mod ir;

pub use ir::{Design, Direction, Node, ProofStep};
pub use legal::{check, check_with, Rules};
pub use lift::{facts, lift};
pub use logic::{derive, Budget};
pub use lower::{lower, Lowered};
pub use parse::{parse_program, parse_query, Clause, Program};
pub use term::{unify, Term};

/// A compiled query.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Compiled {
    /// The derived design.
    pub design: Design,
    /// Verilog-2005.
    pub verilog: String,
    /// Proof sidecar.
    pub proof: String,
}

/// Parse `source`, run `query` or the file's own query, check legality, and lower the result.
///
/// An illegal scalar netlist returns an error and writes no Verilog.
pub fn compile(source: &str, query: Option<&str>, budget: Budget) -> Result<Compiled, String> {
    compile_with(source, query, budget, Rules::default())
}

/// [`compile`], under the given legality rules.
pub fn compile_with(
    source: &str,
    query: Option<&str>,
    budget: Budget,
    rules: Rules,
) -> Result<Compiled, String> {
    let program = parse_program(source)?;
    let query = match query {
        Some(text) => parse_query(text)?,
        None => program
            .query
            .clone()
            .ok_or_else(|| "no query: pass one, or add :- query(...).".to_string())?,
    };
    let design = derive(&program, &query, budget)?;
    check_with(&design, rules)?;
    let lowered = lower(&design)?;
    Ok(Compiled {
        design,
        verilog: lowered.verilog,
        proof: lowered.proof,
    })
}

/// A logic engine that can derive a design from source.
///
/// The built-in engine is [`derive`]. An embedder such as Scryer Prolog
/// can implement this trait and hand back the same [`Design`].
pub trait LogicEngine {
    /// Derive hardware for `query`.
    fn derive(&mut self, source: &str, query: &str, budget: Budget) -> Result<Design, String>;
}

/// A backend that turns a design into a hardware text.
pub trait HdlBackend {
    /// Emit the backend's text.
    fn emit(&self, design: &Design) -> Result<String, String>;
}

/// The built-in Verilog-2005 backend.
pub struct Verilog2005;

impl HdlBackend for Verilog2005 {
    fn emit(&self, design: &Design) -> Result<String, String> {
        check(design)?;
        Ok(lower(design)?.verilog)
    }
}
