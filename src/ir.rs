//! Canonical hardware IR.
//!
//! Every node comes from one successful hardware goal. The proof step on
//! the node is the rule that produced it.

/// Port direction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    /// Input port.
    Input,
    /// Output port.
    Output,
}

impl Direction {
    /// Verilog keyword.
    pub fn keyword(self) -> &'static str {
        match self {
            Direction::Input => "input",
            Direction::Output => "output",
        }
    }

    /// Parse `input` or `output`.
    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "input" => Some(Direction::Input),
            "output" => Some(Direction::Output),
            _ => None,
        }
    }
}

/// One hardware node.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Node {
    /// A module port. Width is in bits.
    Port {
        /// Port name.
        name: String,
        /// Direction.
        direction: Direction,
        /// Bit width.
        width: u32,
    },
    /// A combinational gate.
    Gate {
        /// `and`, `or`, `xor`, `not`, or `mux`.
        op: String,
        /// Input wires, in operand order.
        inputs: Vec<String>,
        /// Output wire.
        output: String,
    },
    /// A rising-edge register.
    ///
    /// `reg/3` has no reset. `reg/4` uses a synchronous active-high reset:
    /// on the rising clock, a 1 on `reset` drives `q` to 0. Between clock
    /// edges, reset does not change `q`.
    Reg {
        /// Data input.
        d: String,
        /// Registered output.
        q: String,
        /// Clock.
        clk: String,
        /// Synchronous active-high reset pin, or `None` for `reg/3`.
        reset: Option<String>,
    },
}

/// One recorded derivation step.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProofStep {
    /// Step index, from 1.
    pub step: u32,
    /// Rule or builtin that succeeded.
    pub rule: String,
    /// Ground goal.
    pub goal: String,
    /// SHA-256 of the canonical step text, chained to the previous hash.
    pub hash: String,
}

/// A derived design.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Design {
    /// Verilog module name.
    pub module: String,
    /// Nodes in derivation order.
    pub nodes: Vec<Node>,
    /// Proof steps, one per recorded goal.
    pub proof: Vec<ProofStep>,
}

impl Design {
    /// Ports in derivation order.
    pub fn ports(&self) -> impl Iterator<Item = (&str, Direction, u32)> {
        self.nodes.iter().filter_map(|node| match node {
            Node::Port {
                name,
                direction,
                width,
            } => Some((name.as_str(), *direction, *width)),
            _ => None,
        })
    }
}
