//! Bounded SLD resolution.
//!
//! Clauses are tried in source order. The first success wins. Unification
//! uses an occurs check. A step budget and a depth budget stop a query
//! that would otherwise run forever.
//!
//! Hardware goals are builtins:
//!
//! - `port(Name, Direction, Width)`
//! - `gate(Op, ...)`
//! - `reg(D, Q, Clk)`
//! - `reg(D, Q, Clk, Reset)` — synchronous active-high reset, Q goes to 0
//!
//! A builtin succeeds only when its arguments are ground. The successful
//! goal becomes one IR node and one proof step.

use std::collections::BTreeMap;

use crate::ir::{Design, Direction, Node, ProofStep};
use crate::parse::{Clause, Program};
use crate::sha256::hex_digest;
use crate::term::{unify, Term};

/// Limits for one query.
#[derive(Clone, Copy, Debug)]
pub struct Budget {
    /// Maximum goal resolutions.
    pub steps: u32,
    /// Maximum rule depth.
    pub depth: u32,
}

impl Default for Budget {
    fn default() -> Self {
        Budget {
            steps: 10_000,
            depth: 64,
        }
    }
}

/// Resolve `query` and collect the hardware it derives.
pub fn derive(program: &Program, query: &Term, budget: Budget) -> Result<Design, String> {
    let mut engine = Engine {
        clauses: &program.clauses,
        budget,
        steps: 0,
        fresh: 0,
        nodes: Vec::new(),
        proof: Vec::new(),
        chain: "prolog-hdl".into(),
    };
    let mut subst = BTreeMap::new();
    match engine.solve(query, &mut subst, 0)? {
        Outcome::Success => {}
        Outcome::Failed { subgoal } => {
            return Err(format!("query failed: {query}; failing subgoal: {subgoal}"));
        }
    }
    if engine.nodes.is_empty() {
        return Err("query derived no hardware".into());
    }
    Ok(Design {
        module: program.module.clone(),
        nodes: engine.nodes,
        proof: engine.proof,
    })
}

struct Engine<'a> {
    clauses: &'a [Clause],
    budget: Budget,
    steps: u32,
    fresh: u32,
    nodes: Vec<Node>,
    proof: Vec<ProofStep>,
    chain: String,
}

/// Result of one goal. Failure names the bound subgoal that could not be proved.
enum Outcome {
    Success,
    Failed { subgoal: Term },
}

impl Engine<'_> {
    fn solve(
        &mut self,
        goal: &Term,
        subst: &mut BTreeMap<String, Term>,
        depth: u32,
    ) -> Result<Outcome, String> {
        if self.steps >= self.budget.steps {
            return Err(format!(
                "inference budget exhausted after {} steps",
                self.budget.steps
            ));
        }
        if depth > self.budget.depth {
            return Err(format!("depth budget exhausted at {}", self.budget.depth));
        }
        self.steps += 1;
        let goal = goal.resolve(subst);
        if let Some(node) = hardware_node(&goal)? {
            self.record(&goal, builtin_name(&goal), node);
            return Ok(Outcome::Success);
        }
        let Some((functor, arity)) = goal.indicator() else {
            return Err(format!("goal is not callable: {goal}"));
        };
        let clauses = self.clauses.to_vec();
        let mut failed_subgoal = None;
        for clause in clauses {
            let Some((head_functor, head_arity)) = clause.head.indicator() else {
                continue;
            };
            if head_functor != functor || head_arity != arity {
                continue;
            }
            self.fresh += 1;
            let suffix = format!("_{}", self.fresh);
            let head = clause.head.rename(&suffix);
            let body: Vec<Term> = clause
                .body
                .iter()
                .map(|term| term.rename(&suffix))
                .collect();
            let mut trial = subst.clone();
            if unify(&goal, &head, &mut trial).is_err() {
                continue;
            }
            let mark_nodes = self.nodes.len();
            let mark_proof = self.proof.len();
            let mark_chain = self.chain.clone();
            self.record_rule(&goal, &functor);
            let mut clause_fail = None;
            for subgoal in &body {
                match self.solve(subgoal, &mut trial, depth + 1)? {
                    Outcome::Success => {}
                    Outcome::Failed { subgoal } => {
                        clause_fail = Some(subgoal);
                        break;
                    }
                }
            }
            if clause_fail.is_none() {
                *subst = trial;
                return Ok(Outcome::Success);
            }
            failed_subgoal = clause_fail;
            self.nodes.truncate(mark_nodes);
            self.proof.truncate(mark_proof);
            self.chain = mark_chain;
        }
        Ok(Outcome::Failed {
            subgoal: failed_subgoal.unwrap_or(goal),
        })
    }

    fn record_rule(&mut self, goal: &Term, rule: &str) {
        self.push_proof(rule, &goal.to_string(), None);
    }

    fn record(&mut self, goal: &Term, rule: &str, node: Node) {
        self.push_proof(rule, &goal.to_string(), Some(node));
    }

    fn push_proof(&mut self, rule: &str, goal: &str, node: Option<Node>) {
        let step = (self.proof.len() as u32) + 1;
        let text = format!("{}|{step}|{rule}|{goal}", self.chain);
        let hash = hex_digest(text.as_bytes());
        self.chain = hash.clone();
        self.proof.push(ProofStep {
            step,
            rule: rule.into(),
            goal: goal.into(),
            hash,
        });
        if let Some(node) = node {
            self.nodes.push(node);
        }
    }
}

fn builtin_name(goal: &Term) -> &str {
    match goal {
        Term::Compound { functor, .. } => functor.as_str(),
        Term::Atom(name) => name.as_str(),
        _ => "goal",
    }
}

fn hardware_node(goal: &Term) -> Result<Option<Node>, String> {
    let Term::Compound { functor, args } = goal else {
        return Ok(None);
    };
    match (functor.as_str(), args.len()) {
        ("port", 3) => {
            require_ground(goal)?;
            let name = atom(&args[0])?;
            let direction = Direction::parse(&atom(&args[1])?)
                .ok_or_else(|| format!("port direction must be input or output: {goal}"))?;
            let width = width(&args[2])?;
            Ok(Some(Node::Port {
                name,
                direction,
                width,
            }))
        }
        ("gate", 3) => gate(goal, args, "not", 1),
        ("gate", 4) => {
            let op = atom(&args[0])?;
            if op == "not" {
                return Err(format!("not takes one input: {goal}"));
            }
            gate(goal, args, &op, 2)
        }
        ("gate", 5) => gate(goal, args, "mux", 3),
        ("reg", 3) => {
            require_ground(goal)?;
            Ok(Some(Node::Reg {
                d: atom(&args[0])?,
                q: atom(&args[1])?,
                clk: atom(&args[2])?,
                reset: None,
            }))
        }
        ("reg", 4) => {
            require_ground(goal)?;
            Ok(Some(Node::Reg {
                d: atom(&args[0])?,
                q: atom(&args[1])?,
                clk: atom(&args[2])?,
                reset: Some(atom(&args[3])?),
            }))
        }
        ("port" | "gate" | "reg", _) => Err(format!("wrong arity for hardware goal {goal}")),
        _ => Ok(None),
    }
}

fn gate(goal: &Term, args: &[Term], expect: &str, inputs: usize) -> Result<Option<Node>, String> {
    require_ground(goal)?;
    let op = atom(&args[0])?;
    if op != expect && !(inputs == 2 && matches!(op.as_str(), "and" | "or" | "xor")) {
        return Err(format!("gate op {op} does not match arity of {goal}"));
    }
    if inputs == 2 && !matches!(op.as_str(), "and" | "or" | "xor") {
        return Err(format!("unknown binary gate {op}"));
    }
    if inputs == 1 && op != "not" {
        return Err(format!("unknown unary gate {op}"));
    }
    if inputs == 3 && op != "mux" {
        return Err(format!("unknown ternary gate {op}"));
    }
    let mut wires = Vec::new();
    for arg in &args[1..] {
        wires.push(atom(arg)?);
    }
    let output = wires.pop().expect("gate has an output");
    Ok(Some(Node::Gate {
        op,
        inputs: wires,
        output,
    }))
}

fn require_ground(goal: &Term) -> Result<(), String> {
    if goal.is_ground() {
        Ok(())
    } else {
        Err(format!("hardware goal is not ground: {goal}"))
    }
}

fn atom(term: &Term) -> Result<String, String> {
    match term {
        Term::Atom(name) => Ok(name.clone()),
        other => Err(format!("expected a wire name, got {other}")),
    }
}

fn width(term: &Term) -> Result<u32, String> {
    match term {
        Term::Int(n) if *n >= 1 && *n <= 1024 => Ok(*n as u32),
        other => Err(format!(
            "width must be an integer from 1 to 1024, got {other}"
        )),
    }
}
