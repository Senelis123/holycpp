//! Compile-time evaluation of `DefinePrint`.
//!
//! HolyC creates constants at compile time with a call that also prints:
//!
//! ```text
//! U0 InitDefines()
//! {
//!   DefinePrint("DCOS","%12.9f",HEX_SIDE*Cos(60.0/180*π));
//! } InitDefines;
//! ```
//!
//! After that line `DCOS` is a number every file in the tree can use, which is
//! how `Apps/ToTheFront` computes its map size. The value is computed here, once,
//! from the expression in the call; nothing is guessed. An expression this
//! evaluator cannot fold is left alone and the name stays unknown, which is the
//! honest outcome.

use crate::ast::{BinOp, Expr, Item, Stmt, UnOp};
use std::collections::HashMap;

/// A folded value: the number, and whether HolyC would call it an integer.
#[derive(Clone, Copy, Debug)]
pub struct Value {
    pub v: f64,
    pub integer: bool,
}

impl Value {
    fn int(v: f64) -> Self {
        Value { v, integer: true }
    }

    fn float(v: f64) -> Self {
        Value { v, integer: false }
    }
}

/// Fold a constant expression, or `None` when it needs the program to run.
pub fn eval(expr: &Expr, known: &HashMap<String, Value>) -> Option<Value> {
    match expr {
        Expr::Int(v) => Some(Value::int(*v as f64)),
        Expr::Char(v) => Some(Value::int(*v as f64)),
        Expr::Float(v) => Some(Value::float(*v)),
        Expr::Bool(v) => Some(Value::int(if *v { 1.0 } else { 0.0 })),
        Expr::Ident(name) => known.get(name).copied(),
        Expr::Unary { op, expr } => {
            let inner = eval(expr, known)?;
            match op {
                UnOp::Neg => Some(Value {
                    v: -inner.v,
                    integer: inner.integer,
                }),
                UnOp::Not => Some(Value::int(if inner.v == 0.0 { 1.0 } else { 0.0 })),
                _ => None,
            }
        }
        Expr::Cast { ty, expr } => {
            // `0x400921FB54442D18(F64)` is how TempleOS writes a float by its
            // bits: π is defined that way in KernelA.HH:51. A conversion would
            // give 4.6e18, a bit pattern gives 3.14159, and only a literal this
            // large can be a double's bits.
            if let (Expr::Int(bits), "F64") = (&**expr, ty.base.as_str()) {
                if *bits > 0xFFFF_FFFF {
                    return Some(Value::float(f64::from_bits(*bits as u64)));
                }
            }
            let inner = eval(expr, known)?;
            let integer = !matches!(ty.base.as_str(), "F64" | "F32");
            Some(Value {
                v: if integer { inner.v.trunc() } else { inner.v },
                integer,
            })
        }
        Expr::Binary { op, lhs, rhs } => {
            let a = eval(lhs, known)?;
            let b = eval(rhs, known)?;
            let both_int = a.integer && b.integer;
            let (x, y) = (a.v, b.v);
            let value = match op {
                BinOp::Add => Value::int(x + y),
                BinOp::Sub => Value::int(x - y),
                BinOp::Mul => Value::int(x * y),
                BinOp::Div => Value::int(x / y),
                BinOp::Rem => Value::int(x % y),
                BinOp::Pow => Value::float(x.powf(y)),
                BinOp::BitAnd => Value::int(((x as i64) & (y as i64)) as f64),
                BinOp::BitOr => Value::int(((x as i64) | (y as i64)) as f64),
                BinOp::BitXor => Value::int(((x as i64) ^ (y as i64)) as f64),
                BinOp::Shl => Value::int(((x as i64) << (y as i64)) as f64),
                BinOp::Shr => Value::int(((x as i64) >> (y as i64)) as f64),
                _ => return None,
            };
            Some(Value {
                integer: both_int && !matches!(op, BinOp::Pow),
                ..value
            })
        }
        Expr::Call { callee, args } => {
            let Expr::Ident(name) = &**callee else {
                return None;
            };
            let mut values = Vec::with_capacity(args.len());
            for arg in args {
                values.push(eval(arg, known)?);
            }
            let x = values.first()?.v;
            match (name.as_str(), values.len()) {
                ("Cos", 1) => Some(Value::float(x.cos())),
                ("Sin", 1) => Some(Value::float(x.sin())),
                ("Tan", 1) => Some(Value::float(x.tan())),
                ("Sqrt", 1) => Some(Value::float(x.sqrt())),
                ("Abs", 1) => Some(Value::float(x.abs())),
                ("Floor", 1) => Some(Value::float(x.floor())),
                ("Ceil", 1) => Some(Value::float(x.ceil())),
                ("Round", 1) => Some(Value::float(x.round())),
                ("ToI64", 1) => Some(Value::int(x.trunc())),
                ("ToF64", 1) => Some(Value::float(x)),
                ("Pow", 2) => Some(Value::float(x.powf(values[1].v))),
                // The bit scans TempleOS uses to turn a block size into a shift
                // count: `#define FAT32_ENTRIES_BITS Bsf(FAT32_ENTRIES_PER_BLK)`.
                ("Bsf", 1) => {
                    let n = x as i64;
                    if n == 0 {
                        None
                    } else {
                        Some(Value::int(n.trailing_zeros() as f64))
                    }
                }
                ("Bsr", 1) => {
                    let n = x as i64;
                    if n <= 0 {
                        None
                    } else {
                        Some(Value::int((63 - n.leading_zeros()) as f64))
                    }
                }
                _ => None,
            }
        }
        _ => None,
    }
}

/// Collect every `DefinePrint("NAME", "format", expression)` in a statement,
/// folding the expression with the constants found so far.
pub fn collect_defines(stmt: &Stmt, known: &mut HashMap<String, Value>) {
    match stmt {
        Stmt::Block(items) => {
            for item in items {
                collect_defines(item, known);
            }
        }
        Stmt::Expr(expr) => collect_in_expr(expr, known),
        Stmt::Decl(d) => {
            if let Some(init) = &d.init {
                collect_in_expr(init, known);
            }
        }
        Stmt::If {
            cond,
            then,
            otherwise,
        } => {
            collect_in_expr(cond, known);
            collect_defines(then, known);
            if let Some(otherwise) = otherwise {
                collect_defines(otherwise, known);
            }
        }
        Stmt::While { cond, body } => {
            collect_in_expr(cond, known);
            collect_defines(body, known);
        }
        Stmt::DoWhile { body, cond } => {
            collect_defines(body, known);
            collect_in_expr(cond, known);
        }
        Stmt::For {
            init,
            cond,
            step,
            body,
        } => {
            if let Some(init) = init {
                collect_defines(init, known);
            }
            if let Some(cond) = cond {
                collect_in_expr(cond, known);
            }
            if let Some(step) = step {
                collect_in_expr(step, known);
            }
            collect_defines(body, known);
        }
        Stmt::Switch { scrutinee, body } => {
            collect_in_expr(scrutinee, known);
            collect_defines(body, known);
        }
        Stmt::Case(expr) | Stmt::CaseRange(expr, _) => collect_in_expr(expr, known),
        Stmt::Return(Some(expr)) => collect_in_expr(expr, known),
        Stmt::Label(_, inner) => collect_defines(inner, known),
        _ => {}
    }
}

fn collect_in_expr(expr: &Expr, known: &mut HashMap<String, Value>) {
    if let Expr::Call { callee, args } = expr {
        if let Expr::Ident(name) = &**callee {
            if name == "DefinePrint" && args.len() >= 3 {
                if let Expr::Str(defined) = &args[0] {
                    if let Some(value) = eval(&args[2], known) {
                        known.insert(defined.clone(), value);
                    }
                }
            }
        }
        for arg in args {
            collect_in_expr(arg, known);
        }
        return;
    }
    match expr {
        Expr::Binary { lhs, rhs, .. } => {
            collect_in_expr(lhs, known);
            collect_in_expr(rhs, known);
        }
        Expr::Unary { expr, .. } | Expr::Cast { expr, .. } => collect_in_expr(expr, known),
        Expr::Comma(items) | Expr::Concat(items) | Expr::Init(items) => {
            for item in items {
                collect_in_expr(item, known);
            }
        }
        Expr::Assign { lhs, rhs, .. } => {
            collect_in_expr(lhs, known);
            collect_in_expr(rhs, known);
        }
        _ => {}
    }
}

/// Walk a whole file, so `DefinePrint` inside a load-time function is found.
pub fn collect_in_items(items: &[Item], known: &mut HashMap<String, Value>) {
    for item in items {
        match item {
            Item::Function(f) => {
                if let Some(body) = &f.body {
                    collect_defines(body, known);
                }
            }
            Item::Stmt(stmt) => collect_defines(stmt, known),
            Item::Decl(d) => {
                if let Some(init) = &d.init {
                    collect_in_expr(init, known);
                }
            }
            _ => {}
        }
    }
}
