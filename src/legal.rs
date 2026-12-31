//! Legality of a derived scalar netlist.
//!
//! `derive` records every successful hardware goal. This pass runs before
//! `lower` and refuses a design that cannot be one Verilog-2005 module.
//! A legal netlist is still not a timing proof.

use std::collections::BTreeMap;

use crate::ir::{Design, Direction, Node};

/// Verilog-2005 reserved identifiers, plus `logic`.
///
/// Icarus Verilog 12.0 on this Thor rejects every name in this list as a
/// module name and as a port name, including under `-g2005`. `logic` is a
/// SystemVerilog keyword that this Icarus still rejects in that mode.
const RESERVED: &[&str] = &[
    "always",
    "and",
    "assign",
    "automatic",
    "begin",
    "buf",
    "bufif0",
    "bufif1",
    "case",
    "casex",
    "casez",
    "cell",
    "cmos",
    "config",
    "deassign",
    "default",
    "defparam",
    "design",
    "disable",
    "edge",
    "else",
    "end",
    "endcase",
    "endconfig",
    "endfunction",
    "endgenerate",
    "endmodule",
    "endprimitive",
    "endspecify",
    "endtable",
    "endtask",
    "event",
    "for",
    "force",
    "forever",
    "fork",
    "function",
    "generate",
    "genvar",
    "highz0",
    "highz1",
    "if",
    "ifnone",
    "incdir",
    "include",
    "initial",
    "inout",
    "input",
    "instance",
    "integer",
    "join",
    "large",
    "liblist",
    "library",
    "localparam",
    "logic",
    "macromodule",
    "medium",
    "module",
    "nand",
    "negedge",
    "nmos",
    "nor",
    "noshowcancelled",
    "not",
    "notif0",
    "notif1",
    "or",
    "output",
    "parameter",
    "pmos",
    "posedge",
    "primitive",
    "pull0",
    "pull1",
    "pulldown",
    "pullup",
    "pulsestyle_ondetect",
    "pulsestyle_onevent",
    "rcmos",
    "real",
    "realtime",
    "reg",
    "release",
    "repeat",
    "rnmos",
    "rpmos",
    "rtran",
    "rtranif0",
    "rtranif1",
    "scalared",
    "showcancelled",
    "signed",
    "small",
    "specify",
    "specparam",
    "strong0",
    "strong1",
    "supply0",
    "supply1",
    "table",
    "task",
    "time",
    "tran",
    "tranif0",
    "tranif1",
    "tri",
    "tri0",
    "tri1",
    "triand",
    "trior",
    "trireg",
    "unsigned",
    "use",
    "vectored",
    "wait",
    "wand",
    "weak0",
    "weak1",
    "while",
    "wire",
    "wor",
    "xnor",
    "xor",
];

fn reserved(name: &str) -> bool {
    RESERVED.binary_search(&name).is_ok()
}

/// Refuse an illegal scalar netlist.
///
/// Each refusal is a distinct error. On success the design is unchanged.
pub fn check(design: &Design) -> Result<(), String> {
    if reserved(&design.module) {
        return Err(format!(
            "module name {} is a Verilog reserved identifier",
            design.module
        ));
    }

    let mut ports: BTreeMap<&str, (Direction, u32)> = BTreeMap::new();
    for node in &design.nodes {
        if let Node::Port {
            name,
            direction,
            width,
        } = node
        {
            if reserved(name) {
                return Err(format!("name {name} is a Verilog reserved identifier"));
            }
            if ports.contains_key(name.as_str()) {
                return Err(format!("duplicate port {name}"));
            }
            ports.insert(name.as_str(), (*direction, *width));
        }
    }

    let mut drivers: BTreeMap<&str, u32> = BTreeMap::new();
    for node in &design.nodes {
        let driven = match node {
            Node::Gate { output, .. } => Some(output.as_str()),
            Node::Reg { q, .. } => Some(q.as_str()),
            Node::Port { .. } => None,
        };
        if let Some(name) = driven {
            if reserved(name) {
                return Err(format!("name {name} is a Verilog reserved identifier"));
            }
            *drivers.entry(name).or_insert(0) += 1;
        }
    }

    for (name, count) in &drivers {
        if *count > 1 {
            return Err(format!("wire {name} has two drivers"));
        }
        if let Some((Direction::Input, _)) = ports.get(name) {
            return Err(format!("input {name} is driven by a gate or register"));
        }
    }

    for (name, (direction, _)) in &ports {
        if *direction == Direction::Output && !drivers.contains_key(name) {
            return Err(format!("output {name} has no driver"));
        }
    }

    for node in &design.nodes {
        for pin in pins(node) {
            if reserved(pin) {
                return Err(format!("name {pin} is a Verilog reserved identifier"));
            }
            if let Some((_, width)) = ports.get(pin) {
                if *width != 1 {
                    return Err(format!("pin {pin} has width {width}"));
                }
                continue;
            }
            if drivers.contains_key(pin) {
                continue;
            }
            return Err(format!("pin {pin} is not a port or a driven internal wire"));
        }
    }

    Ok(())
}

fn pins(node: &Node) -> Vec<&str> {
    match node {
        Node::Port { .. } => Vec::new(),
        Node::Gate { inputs, output, .. } => {
            let mut names: Vec<&str> = inputs.iter().map(String::as_str).collect();
            names.push(output.as_str());
            names
        }
        Node::Reg { d, q, clk, reset } => {
            let mut names = vec![d.as_str(), q.as_str(), clk.as_str()];
            if let Some(rst) = reset {
                names.push(rst.as_str());
            }
            names
        }
    }
}

#[cfg(test)]
mod tests {
    use super::RESERVED;

    #[test]
    fn reserved_identifiers_are_sorted_for_binary_search() {
        let mut sorted = RESERVED.to_vec();
        sorted.sort_unstable();
        assert_eq!(RESERVED, sorted.as_slice());
        assert!(RESERVED.windows(2).all(|pair| pair[0] < pair[1]));
    }
}
