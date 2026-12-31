//! Lift the Verilog subset this crate emits back into IR nodes.
//!
//! The lift reads ports, internal `wire` declarations, `assign` gates, and
//! the register forms written by [`crate::lower`]: the `reg/3` always line
//! and the `reg/4` synchronous-reset always block. It does not try to recover
//! the original rule names.
//! Those stay in the proof sidecar. The lifted nodes are the structural
//! netlist, which can be written back out as Prolog facts.

use crate::ir::{Design, Direction, Node};

/// Parse a module emitted by this crate.
pub fn lift(source: &str) -> Result<Design, String> {
    let mut module = None;
    let mut nodes = Vec::new();
    let mut pending_reg: Option<PendingReg> = None;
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
        if line.starts_with("wire ") {
            continue;
        }
        if let Some(rest) = line.strip_prefix("reg ") {
            let name = rest.trim().trim_end_matches(';').trim();
            let q = name
                .strip_suffix("_q")
                .ok_or_else(|| format!("register {name} is not in the emitted form"))?;
            pending_reg = Some(PendingReg::Declared { q: q.to_string() });
            continue;
        }
        if let Some(rest) = line.strip_prefix("always @(posedge ") {
            let (clk, tail) = rest
                .split_once(')')
                .ok_or_else(|| format!("bad clock line: {line}"))?;
            let clk = clk.trim().to_string();
            let tail = tail.trim();
            if tail == "begin" {
                let q = match pending_reg.take() {
                    Some(PendingReg::Declared { q }) => q,
                    _ => return Err(format!("reset register is missing its declaration: {line}")),
                };
                pending_reg = Some(PendingReg::ResetOpen { q, clk });
                continue;
            }
            let assign = tail.trim_end_matches(';');
            let (lhs, rhs) = assign
                .split_once("<=")
                .ok_or_else(|| format!("bad register assign: {line}"))?;
            let q = lhs
                .trim()
                .strip_suffix("_q")
                .ok_or_else(|| format!("bad register name: {line}"))?;
            pending_reg = Some(PendingReg::Ready {
                d: rhs.trim().to_string(),
                q: q.to_string(),
                clk,
                reset: None,
            });
            continue;
        }
        if let Some(PendingReg::ResetOpen { q, clk }) = pending_reg.as_ref() {
            let (reset, lhs) = parse_reset_if(line)?;
            if lhs != format!("{q}_q") {
                return Err(format!("bad reset assign: {line}"));
            }
            pending_reg = Some(PendingReg::ResetArmed {
                q: q.clone(),
                clk: clk.clone(),
                reset,
            });
            continue;
        }
        if let Some(PendingReg::ResetArmed { q, clk, reset }) = pending_reg.as_ref() {
            let (lhs, d) = parse_reset_else(line)?;
            if lhs != format!("{q}_q") {
                return Err(format!("bad reset else: {line}"));
            }
            pending_reg = Some(PendingReg::Ready {
                d,
                q: q.clone(),
                clk: clk.clone(),
                reset: Some(reset.clone()),
            });
            continue;
        }
        if line == "end" {
            match pending_reg.as_ref() {
                Some(PendingReg::Ready { reset: Some(_), .. }) => continue,
                _ => return Err(format!("cannot lift line: {line}")),
            }
        }
        if let Some(rest) = line.strip_prefix("assign ") {
            let stmt = rest.trim().trim_end_matches(';');
            let (lhs, rhs) = stmt
                .split_once('=')
                .ok_or_else(|| format!("bad assign: {line}"))?;
            let lhs = lhs.trim();
            let rhs = rhs.trim();
            if let Some(PendingReg::Ready { q, .. }) = pending_reg.as_ref() {
                if lhs == q && rhs == format!("{q}_q") {
                    let Some(PendingReg::Ready { d, q, clk, reset }) = pending_reg.take() else {
                        return Err("register is missing its clock".into());
                    };
                    if d.is_empty() || clk.is_empty() {
                        return Err(format!("register {q} is missing its clock"));
                    }
                    nodes.push(Node::Reg { d, q, clk, reset });
                    continue;
                }
            }
            if matches!(
                pending_reg,
                Some(
                    PendingReg::Declared { .. }
                        | PendingReg::ResetOpen { .. }
                        | PendingReg::ResetArmed { .. }
                )
            ) {
                return Err("register is missing its clock".into());
            }
            nodes.push(parse_gate(lhs, rhs)?);
            continue;
        }
        return Err(format!("cannot lift line: {line}"));
    }
    if pending_reg.is_some() {
        return Err("register is missing its output assign".into());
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
            Node::Reg { d, q, clk, reset } => match reset {
                Some(rst) => out.push_str(&format!("reg({d}, {q}, {clk}, {rst}).\n")),
                None => out.push_str(&format!("reg({d}, {q}, {clk}).\n")),
            },
        }
    }
    out
}

enum PendingReg {
    Declared {
        q: String,
    },
    ResetOpen {
        q: String,
        clk: String,
    },
    ResetArmed {
        q: String,
        clk: String,
        reset: String,
    },
    Ready {
        d: String,
        q: String,
        clk: String,
        reset: Option<String>,
    },
}

fn parse_reset_if(line: &str) -> Result<(String, String), String> {
    let rest = line
        .strip_prefix("if (")
        .ok_or_else(|| format!("bad reset test: {line}"))?;
    let (reset, tail) = rest
        .split_once(')')
        .ok_or_else(|| format!("bad reset test: {line}"))?;
    let assign = tail.trim().trim_end_matches(';');
    let (lhs, rhs) = assign
        .split_once("<=")
        .ok_or_else(|| format!("bad reset assign: {line}"))?;
    if rhs.trim() != "1'b0" {
        return Err(format!("reset must drive 1'b0: {line}"));
    }
    Ok((reset.trim().to_string(), lhs.trim().to_string()))
}

fn parse_reset_else(line: &str) -> Result<(String, String), String> {
    let rest = line
        .strip_prefix("else ")
        .ok_or_else(|| format!("bad reset else: {line}"))?;
    let assign = rest.trim().trim_end_matches(';');
    let (lhs, rhs) = assign
        .split_once("<=")
        .ok_or_else(|| format!("bad reset else: {line}"))?;
    Ok((lhs.trim().to_string(), rhs.trim().to_string()))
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
