//! Prolog terms used by the bridge.
//!
//! The subset is atoms, integers, variables, and compound terms. That is
//! enough to name wires and to apply rules. Lists and floats stay out.

use std::collections::BTreeMap;
use std::fmt;

/// A term.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Term {
    /// An atom, including wire names and functor names.
    Atom(String),
    /// A non-negative integer. Widths and budgets use this.
    Int(i64),
    /// A variable. Names are kept so a proof can print the binding.
    Var(String),
    /// `functor(arg, ...)`.
    Compound {
        /// Functor name.
        functor: String,
        /// Arguments.
        args: Vec<Term>,
    },
}

impl Term {
    /// A compound term.
    pub fn compound(functor: impl Into<String>, args: Vec<Term>) -> Self {
        Term::Compound {
            functor: functor.into(),
            args,
        }
    }

    /// Functor and arity, when this term can head a clause.
    pub fn indicator(&self) -> Option<(String, usize)> {
        match self {
            Term::Atom(name) => Some((name.clone(), 0)),
            Term::Compound { functor, args } => Some((functor.clone(), args.len())),
            _ => None,
        }
    }

    /// True when no variable remains.
    pub fn is_ground(&self) -> bool {
        match self {
            Term::Var(_) => false,
            Term::Compound { args, .. } => args.iter().all(Term::is_ground),
            _ => true,
        }
    }

    /// Walk variables through `subst`.
    pub fn resolve(&self, subst: &BTreeMap<String, Term>) -> Term {
        match self {
            Term::Var(name) => match subst.get(name) {
                Some(bound) => bound.resolve(subst),
                None => self.clone(),
            },
            Term::Compound { functor, args } => Term::Compound {
                functor: functor.clone(),
                args: args.iter().map(|arg| arg.resolve(subst)).collect(),
            },
            other => other.clone(),
        }
    }

    /// Rename every variable by appending `suffix`.
    pub fn rename(&self, suffix: &str) -> Term {
        match self {
            Term::Var(name) => Term::Var(format!("{name}{suffix}")),
            Term::Compound { functor, args } => Term::Compound {
                functor: functor.clone(),
                args: args.iter().map(|arg| arg.rename(suffix)).collect(),
            },
            other => other.clone(),
        }
    }
}

impl fmt::Display for Term {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Term::Atom(name) => write!(f, "{name}"),
            Term::Int(n) => write!(f, "{n}"),
            Term::Var(name) => write!(f, "{name}"),
            Term::Compound { functor, args } => {
                write!(f, "{functor}(")?;
                for (i, arg) in args.iter().enumerate() {
                    if i > 0 {
                        write!(f, ", ")?;
                    }
                    write!(f, "{arg}")?;
                }
                write!(f, ")")
            }
        }
    }
}

/// Bind `left` and `right`, with an occurs check.
pub fn unify(left: &Term, right: &Term, subst: &mut BTreeMap<String, Term>) -> Result<(), String> {
    let left = left.resolve(subst);
    let right = right.resolve(subst);
    match (left, right) {
        (a, b) if a == b => Ok(()),
        (Term::Var(name), other) | (other, Term::Var(name)) => {
            if occurs(&name, &other, subst) {
                return Err(format!("occurs check: {name} appears in {other}"));
            }
            subst.insert(name, other);
            Ok(())
        }
        (
            Term::Compound {
                functor: f1,
                args: a1,
            },
            Term::Compound {
                functor: f2,
                args: a2,
            },
        ) if f1 == f2 && a1.len() == a2.len() => {
            for (x, y) in a1.iter().zip(a2.iter()) {
                unify(x, y, subst)?;
            }
            Ok(())
        }
        (a, b) => Err(format!("cannot unify {a} with {b}")),
    }
}

fn occurs(name: &str, term: &Term, subst: &BTreeMap<String, Term>) -> bool {
    match term.resolve(subst) {
        Term::Var(other) => other == name,
        Term::Compound { args, .. } => args.iter().any(|arg| occurs(name, arg, subst)),
        _ => false,
    }
}
