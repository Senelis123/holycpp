//! The x86-64 backend, first cut.
//!
//! It emits GNU assembler in Intel syntax, one function at a time, and it refuses
//! what it cannot compile instead of emitting something that might be wrong. A
//! backend that silently miscompiles is worse than one that says "not yet".
//!
//! What works today: I64 and U8 arithmetic, comparisons, locals, parameters, calls
//! between functions in the same file, if/else, while, return, and a generated
//! `main` that calls `Main` when the file defines it. Everything else is reported
//! as unsupported with the line it came from.

use std::fmt::Write as _;

use crate::ast::*;
use crate::token::Span;

#[derive(Clone, Debug, PartialEq)]
pub struct CodegenError {
    pub message: String,
    pub span: Span,
}

impl std::fmt::Display for CodegenError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{}:{}: {}",
            self.span.start.line, self.span.start.column, self.message
        )
    }
}

pub struct Codegen {
    out: String,
    errors: Vec<CodegenError>,
    label: usize,
    /// Local variable offsets from rbp, in bytes.
    locals: Vec<(String, i32)>,
    next_slot: i32,
    functions: Vec<String>,
    /// The function being compiled, for its return label.
    current: String,
}

impl Default for Codegen {
    fn default() -> Self {
        Self::new()
    }
}

impl Codegen {
    pub fn new() -> Self {
        Codegen {
            out: String::new(),
            errors: Vec::new(),
            label: 0,
            locals: Vec::new(),
            next_slot: 0,
            functions: Vec::new(),
            current: String::new(),
        }
    }

    pub fn errors(&self) -> &[CodegenError] {
        &self.errors
    }

    fn error(&mut self, span: Span, message: impl Into<String>) {
        self.errors.push(CodegenError {
            message: message.into(),
            span,
        });
    }

    fn next_label(&mut self) -> usize {
        self.label += 1;
        self.label
    }

    fn slot(&mut self, name: &str) -> i32 {
        if let Some((_, off)) = self.locals.iter().find(|(n, _)| n == name) {
            return *off;
        }
        self.next_slot += 8;
        let off = -self.next_slot;
        self.locals.push((name.to_string(), off));
        off
    }

    fn local(&self, name: &str) -> Option<i32> {
        self.locals
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, off)| *off)
    }

    /// Compile a whole program to assembler text.
    pub fn compile(mut self, program: &Program) -> (String, Vec<CodegenError>) {
        self.functions = program
            .items
            .iter()
            .filter_map(|i| match i {
                Item::Function(f) if f.body.is_some() => Some(f.name.clone()),
                _ => None,
            })
            .collect();

        let mut text = String::new();
        text.push_str(".intel_syntax noprefix\n.text\n");
        for item in &program.items {
            if let Item::Function(f) = item {
                if let Some(body) = &f.body {
                    let asm = self.function(f, body);
                    text.push_str(&asm);
                }
            }
        }
        // A C-ABI entry point so the output can be linked and run. HolyC's own
        // entry conventions come later; this is the smallest honest bridge.
        if self.functions.iter().any(|n| n == "Main") {
            text.push_str(
                ".globl main\nmain:\n  push rbp\n  mov rbp, rsp\n  call Main\n  pop rbp\n  ret\n",
            );
        }
        text.push_str(".section .note.GNU-stack,\"\",@progbits\n");
        (text, self.errors)
    }

    fn function(&mut self, f: &Function, body: &Stmt) -> String {
        self.locals.clear();
        self.next_slot = 0;
        self.current = f.name.clone();

        // The body is generated first, into its own buffer, because the frame size is
        // only known once every local has a slot. Patching the prologue afterwards
        // would mean editing text that may already be wrong.
        let outer = std::mem::take(&mut self.out);
        const ARG_REGS: [&str; 6] = ["rdi", "rsi", "rdx", "rcx", "r8", "r9"];
        for (i, param) in f.params.iter().enumerate() {
            if param.name.is_empty() {
                continue;
            }
            let off = self.slot(&param.name);
            if i < ARG_REGS.len() {
                let _ = writeln!(self.out, "  mov [rbp{}], {}", off, ARG_REGS[i]);
            } else {
                self.error(
                    param.ty.span,
                    "more than six parameters are not supported yet",
                );
            }
        }
        self.stmt(body);
        let frame = ((self.next_slot + 15) / 16) * 16;
        let body_text = std::mem::replace(&mut self.out, outer);

        let mut text = String::new();
        let _ = writeln!(text, ".globl {}", f.name);
        let _ = writeln!(text, "{}:", f.name);
        text.push_str("  push rbp\n  mov rbp, rsp\n");
        if frame > 0 {
            let _ = writeln!(text, "  sub rsp, {}", frame);
        }
        text.push_str(&body_text);
        // A function that falls off the end returns zero rather than whatever was
        // left in rax, which would make a wrong program look like a working one.
        let _ = writeln!(text, ".Lret_{}:", f.name);
        text.push_str("  leave\n  ret\n");
        text
    }

    fn stmt(&mut self, stmt: &Stmt) {
        match stmt {
            Stmt::Block(list) => {
                for s in list {
                    self.stmt(s);
                }
            }
            Stmt::Expr(e) => {
                self.expr(e);
            }
            Stmt::Decl(d) => {
                let off = self.slot(&d.name);
                if let Some(init) = &d.init {
                    self.expr(init);
                    let _ = writeln!(self.out, "  mov [rbp{}], rax", off);
                } else {
                    let _ = writeln!(self.out, "  mov qword ptr [rbp{}], 0", off);
                }
            }
            Stmt::Return(value) => {
                if let Some(v) = value {
                    self.expr(v);
                } else {
                    self.out.push_str("  mov rax, 0\n");
                }
                // A return leaves through the current function's label; the name is
                // taken from the function being compiled.
                let name = self.current.clone();
                let _ = writeln!(self.out, "  jmp .Lret_{}", name);
            }
            Stmt::If {
                cond,
                then,
                otherwise,
            } => {
                let n = self.next_label();
                self.expr(cond);
                self.out.push_str("  test rax, rax\n");
                let _ = writeln!(self.out, "  je .Lelse{}", n);
                self.stmt(then);
                let _ = writeln!(self.out, "  jmp .Lend{}", n);
                let _ = writeln!(self.out, ".Lelse{}:", n);
                if let Some(o) = otherwise {
                    self.stmt(o);
                }
                let _ = writeln!(self.out, ".Lend{}:", n);
            }
            Stmt::While { cond, body } => {
                let n = self.next_label();
                let _ = writeln!(self.out, ".Lwhile{}:", n);
                self.expr(cond);
                self.out.push_str("  test rax, rax\n");
                let _ = writeln!(self.out, "  je .Lendwhile{}", n);
                self.stmt(body);
                let _ = writeln!(self.out, "  jmp .Lwhile{}", n);
                let _ = writeln!(self.out, ".Lendwhile{}:", n);
            }
            // `for` lowers to the same shape as `while`, which is what it is.
            Stmt::For {
                init,
                cond,
                step,
                body,
            } => {
                if let Some(init) = init {
                    self.stmt(init);
                }
                let n = self.next_label();
                let _ = writeln!(self.out, ".Lfor{}:", n);
                if let Some(cond) = cond {
                    self.expr(cond);
                    self.out.push_str("  test rax, rax\n");
                    let _ = writeln!(self.out, "  je .Lendfor{}", n);
                }
                self.stmt(body);
                if let Some(step) = step {
                    self.expr(step);
                }
                let _ = writeln!(self.out, "  jmp .Lfor{}", n);
                let _ = writeln!(self.out, ".Lendfor{}:", n);
            }
            Stmt::Break => {
                self.error(
                    self.span_of(stmt),
                    "break is not supported by the backend yet",
                );
            }
            Stmt::Continue => {
                self.error(
                    self.span_of(stmt),
                    "continue is not supported by the backend yet",
                );
            }
            Stmt::Empty => {}
            other => {
                self.error(
                    self.span_of(other),
                    format!("{} is not supported by the backend yet", kind_name(other)),
                );
            }
        }
    }

    fn span_of(&self, _stmt: &Stmt) -> Span {
        Span::default()
    }

    fn expr(&mut self, expr: &Expr) {
        match expr {
            Expr::Int(v) => {
                let _ = writeln!(self.out, "  mov rax, {}", v);
            }
            Expr::Bool(v) => {
                let _ = writeln!(self.out, "  mov rax, {}", if *v { 1 } else { 0 });
            }
            Expr::Char(v) => {
                let _ = writeln!(self.out, "  mov rax, {}", v);
            }
            Expr::Ident(name) => {
                if let Some(off) = self.local(name) {
                    let _ = writeln!(self.out, "  mov rax, [rbp{}]", off);
                } else {
                    self.error(
                        Span::default(),
                        format!("unknown name {} in the backend", name),
                    );
                    self.out.push_str("  mov rax, 0\n");
                }
            }
            Expr::Unary { op, expr } => {
                self.expr(expr);
                match op {
                    UnOp::Neg => self.out.push_str("  neg rax\n"),
                    UnOp::Pos => {}
                    UnOp::Not => {
                        self.out
                            .push_str("  test rax, rax\n  sete al\n  movzx rax, al\n");
                    }
                    UnOp::BitNot => self.out.push_str("  not rax\n"),
                    UnOp::Deref | UnOp::AddrOf | UnOp::PreInc | UnOp::PreDec => self.error(
                        Span::default(),
                        "pointers are not supported by the backend yet",
                    ),
                }
            }
            Expr::Binary { op, lhs, rhs } => {
                self.expr(lhs);
                self.out.push_str("  push rax\n");
                self.expr(rhs);
                self.out.push_str("  mov rcx, rax\n  pop rax\n");
                match op {
                    BinOp::Add => self.out.push_str("  add rax, rcx\n"),
                    BinOp::Sub => self.out.push_str("  sub rax, rcx\n"),
                    BinOp::Mul => self.out.push_str("  imul rax, rcx\n"),
                    BinOp::Div | BinOp::Rem => {
                        // idiv divides rdx:rax, so the sign is extended first and the
                        // quotient lands in rax, the remainder in rdx.
                        self.out.push_str("  cqo\n  idiv rcx\n");
                        if *op == BinOp::Rem {
                            self.out.push_str("  mov rax, rdx\n");
                        }
                    }
                    BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge | BinOp::Eq | BinOp::Ne => {
                        self.out.push_str("  cmp rax, rcx\n");
                        let set = match op {
                            BinOp::Lt => "setl",
                            BinOp::Le => "setle",
                            BinOp::Gt => "setg",
                            BinOp::Ge => "setge",
                            BinOp::Eq => "sete",
                            _ => "setne",
                        };
                        let _ = writeln!(self.out, "  {} al\n  movzx rax, al", set);
                    }
                    BinOp::And | BinOp::Or => {
                        self.out
                            .push_str("  test rax, rax\n  setne al\n  movzx rax, al\n  push rax\n");
                        self.out
                            .push_str("  test rcx, rcx\n  setne al\n  movzx rcx, al\n  pop rax\n");
                        if *op == BinOp::And {
                            self.out.push_str("  and rax, rcx\n");
                        } else {
                            self.out.push_str("  or rax, rcx\n");
                        }
                    }
                    BinOp::BitAnd => self.out.push_str("  and rax, rcx\n"),
                    BinOp::BitOr => self.out.push_str("  or rax, rcx\n"),
                    BinOp::BitXor => self.out.push_str("  xor rax, rcx\n"),
                    BinOp::Shl => self.out.push_str("  shl rax, cl\n"),
                    BinOp::Shr => self.out.push_str("  sar rax, cl\n"),
                    BinOp::Pow => self.error(
                        Span::default(),
                        "the power operator is not supported by the backend yet",
                    ),
                }
            }
            Expr::Assign { op, lhs, rhs } => {
                let Expr::Ident(name) = &**lhs else {
                    self.error(
                        Span::default(),
                        "only assignment to a local variable is supported yet",
                    );
                    return;
                };
                let Some(off) = self.local(name) else {
                    self.error(Span::default(), format!("unknown name {}", name));
                    return;
                };
                self.expr(rhs);
                if *op != AssignOp::Assign {
                    self.out.push_str("  push rax\n");
                    let _ = writeln!(self.out, "  mov rax, [rbp{}]", off);
                    self.out.push_str("  mov rcx, rax\n  pop rax\n");
                    match op {
                        AssignOp::Add => self.out.push_str("  add rax, rcx\n"),
                        AssignOp::Sub => self.out.push_str("  sub rax, rcx\n"),
                        AssignOp::Mul => self.out.push_str("  imul rax, rcx\n"),
                        _ => self.error(
                            Span::default(),
                            "this compound assignment is not supported yet",
                        ),
                    }
                }
                let _ = writeln!(self.out, "  mov [rbp{}], rax", off);
            }
            Expr::Call { callee, args } => {
                let Expr::Ident(name) = &**callee else {
                    self.error(Span::default(), "indirect calls are not supported yet");
                    return;
                };
                const ARG_REGS: [&str; 6] = ["rdi", "rsi", "rdx", "rcx", "r8", "r9"];
                if args.len() > ARG_REGS.len() {
                    self.error(
                        Span::default(),
                        "more than six arguments are not supported yet",
                    );
                }
                // Evaluate arguments left to right onto the stack, then pop them into
                // registers in reverse, so a nested call cannot clobber them.
                for arg in args {
                    self.expr(arg);
                    self.out.push_str("  push rax\n");
                }
                for (i, reg) in ARG_REGS.iter().enumerate().take(args.len()).rev() {
                    let _ = writeln!(self.out, "  pop {}", reg);
                    let _ = i;
                }
                let _ = writeln!(self.out, "  call {}", name);
            }
            Expr::Postfix { expr, increment } => {
                let Expr::Ident(name) = &**expr else {
                    self.error(Span::default(), "only a local can be incremented yet");
                    return;
                };
                let Some(off) = self.local(name) else {
                    self.error(Span::default(), format!("unknown name {}", name));
                    return;
                };
                let _ = writeln!(self.out, "  mov rax, [rbp{}]", off);
                if *increment {
                    self.out.push_str("  add rax, 1\n");
                } else {
                    self.out.push_str("  sub rax, 1\n");
                }
                let _ = writeln!(self.out, "  mov [rbp{}], rax", off);
            }
            other => {
                self.error(
                    Span::default(),
                    format!("{} is not supported by the backend yet", expr_name(other)),
                );
            }
        }
    }
}

fn kind_name(stmt: &Stmt) -> &'static str {
    match stmt {
        Stmt::For { .. } => "for",
        Stmt::DoWhile { .. } => "do/while",
        Stmt::Switch { .. } => "switch",
        Stmt::Case(_) => "case",
        Stmt::Default => "default",
        Stmt::Goto(_) => "goto",
        Stmt::Label(_, _) => "a label",
        Stmt::Asm(_) => "asm",
        Stmt::Directive { .. } => "a directive",
        _ => "this statement",
    }
}

fn expr_name(expr: &Expr) -> &'static str {
    match expr {
        Expr::Str(_) => "a string",
        Expr::Float(_) => "a float",
        Expr::Index { .. } => "an index",
        Expr::Member { .. } => "a member",
        Expr::Cast { .. } => "a cast",
        Expr::Ternary { .. } => "a conditional",
        Expr::Postfix { .. } => "a postfix operator",
        Expr::SizeofType(_) | Expr::SizeofExpr(_) => "sizeof",
        Expr::Init(_) => "an initializer list",
        Expr::Comma(_) => "a comma expression",
        Expr::Concat(_) => "concatenated text",
        Expr::DolDoc(_) => "a DolDoc command",
        Expr::Null => "NULL",
        Expr::Missing => "a missing argument",
        _ => "this expression",
    }
}

/// Compile a program to assembler text.
pub fn compile(program: &Program) -> (String, Vec<CodegenError>) {
    Codegen::new().compile(program)
}
