//! Compile a Prolog hardware query, or lift a module back to facts.
//!
//! ```text
//! prolog-hdl compile FILE [--query GOAL] [--out FILE] [--proof FILE]
//! prolog-hdl lift FILE
//! ```

use std::env;
use std::fs;
use std::process;

use prolog_hdl::{compile, facts, lift, Budget};

fn main() {
    let mut args = env::args().skip(1);
    let cmd = args.next().unwrap_or_else(|| "help".into());
    let code = match cmd.as_str() {
        "compile" => cmd_compile(args.collect()),
        "lift" => cmd_lift(args.collect()),
        _ => {
            eprintln!("usage: prolog-hdl compile FILE [--query GOAL] [--out FILE] [--proof FILE]");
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
    let source = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(err) => {
            eprintln!("read {path}: {err}");
            return 2;
        }
    };
    match compile(&source, query.as_deref(), Budget::default()) {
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
