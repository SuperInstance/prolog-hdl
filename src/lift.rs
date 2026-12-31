//! Lift the Verilog subset this crate emits back into IR nodes.
//!
//! The lift reads ports, `assign` gates, and the register form written by
//! [`crate::lower`]. It does not try to recover the original rule names.
//! Those stay in the proof sidecar. The lifted nodes are the structural
//! netlist, which can be written back out as Prolog facts.

use crate::ir::{Design, Direction, Node};

/// Parse a module emitted by this crate.
pub fn lift(source: &str) -> Result<Design, String> {
    let mut module = None;
    let mut nodes = Vec::new();
    let mut pending_reg: Option<(String, String, String)> = None;
    for raw in source.lines() {
        let line = raw.split("//").next().unwrap_or("").trim();
        if line.is_empty() || line == ");" || line == "endmodule" {
            continue;
        }
        if let Some(rest) = line.strip_prefix("module ") {
            let name = rest.split('(').next().unwrap_or("").trim();
            if name.is_empty() {
                return Err("module has no name".into());
            }
            module = Some(name.to_string());
            continue;
        }
        if let Some(port) = parse_port(line)? {
            nodes.push(port);
            continue;
        }
        if let Some(rest) = line.strip_prefix("reg ") {
            let name = rest.trim().trim_end_matches(';').trim();
            let q = name
                .strip_suffix("_q")
                .ok_or_else(|| format!("register {name} is not in the emitted form"))?;
            pending_reg = Some((String::new(), q.to_string(), String::new()));
            continue;
        }
        if let Some(rest) = line.strip_prefix("always @(posedge ") {
            let (clk, tail) = rest
                .split_once(')')
                .ok_or_else(|| format!("bad clock line: {line}"))?;
            let assign = tail.trim().trim_end_matches(';');
            let (lhs, rhs) = assign
                .split_once("<=")
                .ok_or_else(|| format!("bad register assign: {line}"))?;
            let q = lhs
                .trim()
                .strip_suffix("_q")
                .ok_or_else(|| format!("bad register name: {line}"))?;
            pending_reg = Some((
                rhs.trim().to_string(),
                q.to_string(),
                clk.trim().to_string(),
            ));
            continue;
        }
        if let Some(rest) = line.strip_prefix("assign ") {
            let stmt = rest.trim().trim_end_matches(';');
            let (lhs, rhs) = stmt
                .split_once('=')
                .ok_or_else(|| format!("bad assign: {line}"))?;
            let lhs = lhs.trim();
            let rhs = rhs.trim();
            if let Some((_, q, _)) = pending_reg.as_ref() {
                if lhs == q && rhs == format!("{q}_q") {
                    let (d, q, clk) = pending_reg.take().expect("pending register");
                    if d.is_empty() || clk.is_empty() {
                        return Err(format!("register {q} is missing its clock"));
                    }
                    nodes.push(Node::Reg { d, q, clk });
                    continue;
                }
            }
            nodes.push(parse_gate(lhs, rhs)?);
            continue;
        }
        return Err(format!("cannot lift line: {line}"));
    }
    let module = module.ok_or_else(|| "no module".to_string())?;
    Ok(Design {
        module,
        nodes,
        proof: Vec::new(),
    })
}

/// Write lifted nodes as Prolog facts.
pub fn facts(design: &Design) -> String {
    let mut out = format!(":- module({}).\n", design.module);
    for node in &design.nodes {
        match node {
            Node::Port {
                name,
                direction,
                width,
            } => out.push_str(&format!(
                "port({name}, {}, {width}).\n",
                match direction {
                    Direction::Input => "input",
                    Direction::Output => "output",
                }
            )),
            Node::Gate { op, inputs, output } => {
                out.push_str(&format!("gate({op}, {}, {output}).\n", inputs.join(", ")));
            }
            Node::Reg { d, q, clk } => out.push_str(&format!("reg({d}, {q}, {clk}).\n")),
        }
    }
    out
}

fn parse_port(line: &str) -> Result<Option<Node>, String> {
    let line = line.trim_end_matches(',').trim();
    let (direction, rest) = if let Some(rest) = line.strip_prefix("input wire ") {
        (Direction::Input, rest)
    } else if let Some(rest) = line.strip_prefix("output wire ") {
        (Direction::Output, rest)
    } else {
        return Ok(None);
    };
    let rest = rest.trim();
    if let Some(rest) = rest.strip_prefix('[') {
        let (range, name) = rest
            .split_once(']')
            .ok_or_else(|| format!("bad port width: {line}"))?;
        let high = range
            .split_once(':')
            .and_then(|(high, _)| high.trim().parse::<u32>().ok())
            .ok_or_else(|| format!("bad port width: {line}"))?;
        return Ok(Some(Node::Port {
            name: name.trim().to_string(),
            direction,
            width: high + 1,
        }));
    }
    Ok(Some(Node::Port {
        name: rest.to_string(),
        direction,
        width: 1,
    }))
}

fn parse_gate(output: &str, rhs: &str) -> Result<Node, String> {
    if let Some(input) = rhs.strip_prefix('~') {
        return Ok(Node::Gate {
            op: "not".into(),
            inputs: vec![input.trim().to_string()],
            output: output.into(),
        });
    }
    if let Some((sel, rest)) = rhs.split_once('?') {
        let (high, low) = rest
            .split_once(':')
            .ok_or_else(|| format!("bad mux: {rhs}"))?;
        return Ok(Node::Gate {
            op: "mux".into(),
            inputs: vec![
                sel.trim().to_string(),
                low.trim().to_string(),
                high.trim().to_string(),
            ],
            output: output.into(),
        });
    }
    for (op, symbol) in [("and", '&'), ("or", '|'), ("xor", '^')] {
        if let Some((left, right)) = rhs.split_once(symbol) {
            return Ok(Node::Gate {
                op: op.into(),
                inputs: vec![left.trim().to_string(), right.trim().to_string()],
                output: output.into(),
            });
        }
    }
    Err(format!("cannot lift expression {rhs}"))
}
