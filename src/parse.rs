//! Parser for the bridge's Prolog subset.
//!
//! Accepted clauses are facts and rules. A file may also carry
//! `:- module(name).` and `:- query(goal).`. Cut, lists, and operators
//! other than `:-` and `,` are rejected.

use crate::term::Term;

/// One clause.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Clause {
    /// Head.
    pub head: Term,
    /// Body goals, empty for a fact.
    pub body: Vec<Term>,
}

/// A parsed source file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Program {
    /// Module name for the emitted Verilog. Defaults to `design`.
    ///
    /// `design` is a Verilog reserved identifier. `compile` refuses that
    /// default and writes no Verilog.
    pub module: String,
    /// Query to run when the caller does not pass one.
    pub query: Option<Term>,
    /// Clauses in source order. The first matching clause wins.
    pub clauses: Vec<Clause>,
}

/// Parse a source file.
pub fn parse_program(source: &str) -> Result<Program, String> {
    let mut parser = Parser {
        chars: source.chars().collect(),
        i: 0,
    };
    let mut program = Program {
        module: "design".into(),
        query: None,
        clauses: Vec::new(),
    };
    loop {
        parser.skip()?;
        if parser.eof() {
            break;
        }
        if parser.starts_with(":-") {
            parser.i += 2;
            let term = parser.term()?;
            parser.expect('.')?;
            match term {
                Term::Compound { functor, args } if functor == "module" && args.len() == 1 => {
                    program.module = atom_name(&args[0])?;
                }
                Term::Compound { functor, args } if functor == "query" && args.len() == 1 => {
                    program.query = Some(args[0].clone());
                }
                other => return Err(format!("unknown directive {other}")),
            }
        } else {
            let head = parser.term()?;
            parser.skip()?;
            let body = if parser.starts_with(":-") {
                parser.i += 2;
                parser.goals()?
            } else {
                Vec::new()
            };
            parser.expect('.')?;
            if head.indicator().is_none() {
                return Err(format!("clause head must be an atom or compound: {head}"));
            }
            program.clauses.push(Clause { head, body });
        }
    }
    Ok(program)
}

/// Parse one query term.
pub fn parse_query(source: &str) -> Result<Term, String> {
    let mut parser = Parser {
        chars: source.trim().trim_end_matches('.').chars().collect(),
        i: 0,
    };
    let term = parser.term()?;
    parser.skip()?;
    if !parser.eof() {
        return Err("trailing text after query".into());
    }
    Ok(term)
}

fn atom_name(term: &Term) -> Result<String, String> {
    match term {
        Term::Atom(name) => Ok(name.clone()),
        other => Err(format!("expected an atom, got {other}")),
    }
}

struct Parser {
    chars: Vec<char>,
    i: usize,
}

impl Parser {
    fn eof(&self) -> bool {
        self.i >= self.chars.len()
    }

    fn starts_with(&self, text: &str) -> bool {
        text.chars()
            .enumerate()
            .all(|(n, ch)| self.chars.get(self.i + n) == Some(&ch))
    }

    fn skip(&mut self) -> Result<(), String> {
        loop {
            while self.chars.get(self.i).is_some_and(|ch| ch.is_whitespace()) {
                self.i += 1;
            }
            if self.chars.get(self.i) == Some(&'%') {
                while self.chars.get(self.i).is_some_and(|ch| *ch != '\n') {
                    self.i += 1;
                }
                continue;
            }
            return Ok(());
        }
    }

    fn expect(&mut self, ch: char) -> Result<(), String> {
        self.skip()?;
        if self.chars.get(self.i) == Some(&ch) {
            self.i += 1;
            Ok(())
        } else {
            Err(format!("expected '{ch}'"))
        }
    }

    fn goals(&mut self) -> Result<Vec<Term>, String> {
        let mut goals = vec![self.term()?];
        loop {
            self.skip()?;
            if self.chars.get(self.i) == Some(&',') {
                self.i += 1;
                goals.push(self.term()?);
            } else {
                return Ok(goals);
            }
        }
    }

    fn term(&mut self) -> Result<Term, String> {
        self.skip()?;
        let Some(ch) = self.chars.get(self.i).copied() else {
            return Err("expected a term".into());
        };
        if ch.is_ascii_digit()
            || (ch == '-'
                && self
                    .chars
                    .get(self.i + 1)
                    .is_some_and(|c| c.is_ascii_digit()))
        {
            return self.integer();
        }
        if ch.is_ascii_uppercase() || ch == '_' {
            return Ok(Term::Var(self.ident()?));
        }
        if ch.is_ascii_lowercase() {
            let name = self.ident()?;
            self.skip()?;
            if self.chars.get(self.i) == Some(&'(') {
                self.i += 1;
                let mut args = vec![self.term()?];
                loop {
                    self.skip()?;
                    match self.chars.get(self.i) {
                        Some(',') => {
                            self.i += 1;
                            args.push(self.term()?);
                        }
                        Some(')') => {
                            self.i += 1;
                            break;
                        }
                        _ => return Err(format!("expected ',' or ')' in {name}")),
                    }
                }
                return Ok(Term::compound(name, args));
            }
            return Ok(Term::Atom(name));
        }
        Err(format!("unexpected character '{ch}'"))
    }

    fn ident(&mut self) -> Result<String, String> {
        let start = self.i;
        while self
            .chars
            .get(self.i)
            .is_some_and(|ch| ch.is_ascii_alphanumeric() || *ch == '_')
        {
            self.i += 1;
        }
        if self.i == start {
            return Err("expected a name".into());
        }
        Ok(self.chars[start..self.i].iter().collect())
    }

    fn integer(&mut self) -> Result<Term, String> {
        let start = self.i;
        if self.chars.get(self.i) == Some(&'-') {
            self.i += 1;
        }
        while self.chars.get(self.i).is_some_and(|ch| ch.is_ascii_digit()) {
            self.i += 1;
        }
        let text: String = self.chars[start..self.i].iter().collect();
        text.parse::<i64>()
            .map(Term::Int)
            .map_err(|_| format!("bad integer {text}"))
    }
}
