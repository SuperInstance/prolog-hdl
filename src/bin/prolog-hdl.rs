//! Compile a Prolog hardware query, or lift a module back to facts.
//!
//! ```text
//! prolog-hdl compile FILE [--query GOAL] [--out FILE] [--proof FILE] [--steps N] [--depth N] [--allow-gated-clocks]
//! prolog-hdl lift FILE
//! ```

use std::env;
use std::fs;
use std::process;

use prolog_hdl::{compile_with, facts, lift, Budget, Rules};

fn main() {
    let mut args = env::args().skip(1);
    let cmd = args.next().unwrap_or_else(|| "help".into());
    let code = match cmd.as_str() {
        "compile" => cmd_compile(args.collect()),
        "lift" => cmd_lift(args.collect()),
        _ => {
            eprintln!(
                "usage: prolog-hdl compile FILE [--query GOAL] [--out FILE] [--proof FILE] [--steps N] [--depth N] [--allow-gated-clocks]"
            );
            eprintln!("       prolog-hdl lift FILE");
            2
        }
    };
    process::exit(code);
}

fn cmd_compile(args: Vec<String>) -> i32 {
    let Some(path) = args.first() else {
        eprintln!("compile needs a source file");
        return 2;
    };
    let query = flag(&args, "--query");
    let out = flag(&args, "--out");
    let proof_path = flag(&args, "--proof");
    let budget = match budget_from(&args) {
        Ok(budget) => budget,
        Err(err) => {
            eprintln!("{err}");
            return 2;
        }
    };
    let source = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(err) => {
            eprintln!("read {path}: {err}");
            return 2;
        }
    };
    let rules = Rules {
        allow_gated_clocks: args.iter().any(|a| a == "--allow-gated-clocks"),
    };
    match compile_with(&source, query.as_deref(), budget, rules) {
        Ok(compiled) => {
            if let Some(path) = out {
                if let Err(err) = fs::write(&path, &compiled.verilog) {
                    eprintln!("write {path}: {err}");
                    return 2;
                }
                println!("wrote {path}");
            } else {
                print!("{}", compiled.verilog);
            }
            if let Some(path) = proof_path {
                if let Err(err) = fs::write(&path, &compiled.proof) {
                    eprintln!("write {path}: {err}");
                    return 2;
                }
                println!("proof {path}");
            }
            if let Some(last) = compiled.design.proof.last() {
                println!("proof-tip {}", last.hash);
            }
            println!("nodes {}", compiled.design.nodes.len());
            0
        }
        Err(err) => {
            eprintln!("{err}");
            2
        }
    }
}

fn cmd_lift(args: Vec<String>) -> i32 {
    let Some(path) = args.first() else {
        eprintln!("lift needs a Verilog file");
        return 2;
    };
    let source = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(err) => {
            eprintln!("read {path}: {err}");
            return 2;
        }
    };
    match lift(&source) {
        Ok(design) => {
            print!("{}", facts(&design));
            0
        }
        Err(err) => {
            eprintln!("{err}");
            2
        }
    }
}

fn flag(args: &[String], name: &str) -> Option<String> {
    args.windows(2)
        .find(|pair| pair[0] == name)
        .map(|pair| pair[1].clone())
}

fn budget_from(args: &[String]) -> Result<Budget, String> {
    let mut budget = Budget::default();
    if let Some(value) = required_flag(args, "--steps")? {
        budget.steps = parse_budget_value("--steps", &value)?;
    }
    if let Some(value) = required_flag(args, "--depth")? {
        budget.depth = parse_budget_value("--depth", &value)?;
    }
    Ok(budget)
}

fn required_flag(args: &[String], name: &str) -> Result<Option<String>, String> {
    let Some(index) = args.iter().position(|arg| arg == name) else {
        return Ok(None);
    };
    match args.get(index + 1) {
        Some(value) if !value.starts_with("--") => Ok(Some(value.clone())),
        _ => Err(format!("{name} needs an integer")),
    }
}

fn parse_budget_value(name: &str, value: &str) -> Result<u32, String> {
    value
        .parse::<u32>()
        .map_err(|_| format!("{name} needs an integer, got {value}"))
}
