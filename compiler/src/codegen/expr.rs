//! The expression emitter: one `match` on the shape of a value, moved out of
//! `codegen.rs` unchanged when that file grew past what the editor could carry.
//! Nothing here changed in the move.

use super::*;

impl Codegen {
    pub(super) fn expr(&mut self, expr: &Expr) {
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
            Expr::Float(v) => {
                let _ = writeln!(self.out, "  movabs rax, {}", v.to_bits());
            }
            Expr::Cast { ty, expr: inner } => {
                self.expr(inner);
                let from_float = self
                    .expr_type(inner)
                    .map(|t| t.base == "F64" || t.base == "F32")
                    .unwrap_or(false);
                let to_float = ty.base == "F64" || ty.base == "F32";
                match (from_float, to_float) {
                    (true, false) => {
                        self.out
                            .push_str("  movq xmm0, rax\n  cvttsd2si rax, xmm0\n");
                        // The value is cut to the target width here too, the way the
                        // integer cast below is: a float landing in a narrow integer
                        // kept its whole value.
                        self.narrow_to(ty);
                    }
                    (false, true) => {
                        let unsigned64 = self
                            .expr_type(inner)
                            .map(|t| Self::is_u64(&t))
                            .unwrap_or(false);
                        self.int_to_double(unsigned64);
                        self.out.push_str("  movq rax, xmm0\n");
                    }
                    _ => {
                        // A cast to a narrow integer truncates: `(U8)540` is 28.
                        // Before this the cast only converted between a float and
                        // an integer, so a narrow cast did nothing at all outside a
                        // store - and a store truncated it only by luck. `(U8)a` in
                        // an argument, in a sum or in a comparison kept all of `a`:
                        // a differential run against gcc answered 359 where 341 was
                        // right, because a value that should have wrapped to 28
                        // stayed 540 and turned a `>` the other way.
                        self.narrow_to(ty);
                    }
                }
            }
            // `CDirEntry.start` is a constant offset, not a load.
            Expr::Member { base, name, arrow } => {
                if let Expr::Ident(class) = &**base {
                    if !*arrow && self.layouts.contains_key(class) {
                        match self.field(class, name) {
                            Some((off, _)) => {
                                let _ = writeln!(self.out, "  mov rax, {}", off);
                            }
                            None => self
                                .error(Span::default(), format!("{} has no field {}", class, name)),
                        }
                        return;
                    }
                }
                // An array member used as a value decays to its address, the way an
                // array name does. Loading it read the array's first eight bytes as if
                // they were the value: `Sum(s.v,3)` passed the numbers 40 and 1 as an
                // address and the call read garbage.
                let is_array = self
                    .expr_type(expr)
                    .map(|t| t.array.is_some() || !t.more.is_empty())
                    .unwrap_or(false);
                if is_array {
                    self.lvalue_addr(expr);
                    return;
                }
                let size = self.expr_type(expr).map(|t| size_of(&t)).unwrap_or(8);
                // A four-byte load is signed or unsigned by its own type: reading
                // `U32 v=4000000000` with a sign extension gave -294967296, and a
                // switch on it matched no case at all.
                let unsigned = self
                    .expr_type(expr)
                    .map(|t| {
                        matches!(t.base.as_str(), "U8" | "U16" | "U32" | "U64" | "Bool")
                    })
                    .unwrap_or(false);
                if self.lvalue_addr(expr) {
                    if size == 1 {
                        if unsigned {
                            self.out.push_str("  movzx rax, byte ptr [rax]\n");
                        } else {
                            self.out.push_str("  movsx rax, byte ptr [rax]\n");
                        }
                    } else if size == 2 {
                        if unsigned {
                            self.out.push_str("  movzx rax, word ptr [rax]\n");
                        } else {
                            self.out.push_str("  movsx rax, word ptr [rax]\n");
                        }
                    } else if size == 4 {
                        if unsigned {
                            self.out.push_str("  mov eax, dword ptr [rax]\n");
                        } else {
                            self.out.push_str("  movsxd rax, dword ptr [rax]\n");
                        }
                    } else {
                        self.out.push_str("  mov rax, [rax]\n");
                    }
                }
            }
            Expr::Str(value) => self.text(value),
            // A `$...$` DolDoc command is documentation that sits in the source. In
            // value position its text is the honest value; HolyC keeps these out of
            // the code it runs, and refusing them stopped 36 files from compiling.
            Expr::DolDoc(value) => self.text(value),
            // `"" x;` prints a value with the format its own type gives it. The
            // leading empty literal is what makes the statement a print, and with no
            // comma after it there is no format to read: HolyC prints an integer as
            // its decimal, a float as `%f`, and a `U8*` as the text it points at.
            Expr::Concat(parts)
                if parts.len() == 2
                    && matches!(&parts[0], Expr::Str(text) if text.is_empty())
                    && self.default_print_format(&parts[1]).is_some() =>
            {
                let fmt = self.default_print_format(&parts[1]).unwrap_or(Expr::Str(String::new()));
                self.variadic_print_call(&[fmt, parts[1].clone()]);
            }
            // `"A" "B"` is one string, and HolyC writes long messages this way. When
            // every part is a literal the join happens here, at compile time.
            Expr::Concat(parts) => {
                let mut joined = String::new();
                let mut literal = true;
                for part in parts {
                    match part {
                        Expr::Str(text) => joined.push_str(text),
                        // A `$...$` DolDoc command is documentation, and a run of it
                        // next to a literal is still text.
                        Expr::DolDoc(text) => joined.push_str(text),
                        _ => literal = false,
                    }
                }
                if literal {
                    self.text(&joined);
                } else {
                    if std::env::var("HOLYC_DEBUG_CONCAT").is_ok() {
                        eprintln!("concat parts: {:?}", parts);
                    }
                    self.error(
                        Span::default(),
                        "concatenated text is not supported by the backend yet",
                    );
                }
            }
            Expr::Null | Expr::Missing => {
                self.out.push_str("  xor rax, rax\n");
            }
            Expr::SizeofType(ty) => {
                let _ = writeln!(self.out, "  mov rax, {}", size_of(ty));
            }
            Expr::SizeofExpr(inner) => match self.expr_type(inner) {
                Some(ty) => {
                    // A pointer is eight bytes whatever it points at. Asking the class
                    // table first made `sizeof(p)` the size of the class `p` points at,
                    // so `sizeof(P)+sizeof(p)` read 32 where gcc says 24.
                    // An array is its whole length, class element or not: asking the
                    // class table first made `sizeof(t)` on `P t[3]` answer one class
                    // (16) where gcc answers 48.
                    let size = if ty.pointers > 0 || ty.array.is_some() {
                        self.size_of_ty(&ty)
                    } else {
                        self.class_size(&ty.base).unwrap_or_else(|| size_of(&ty))
                    };
                    let _ = writeln!(self.out, "  mov rax, {}", size);
                }
                // `sizeof(CD3I32)` names a type, not a value: the class is laid out
                // even though there is nothing to take the type of.
                None if matches!(&**inner, Expr::Ident(name)
                    if self.class_size(name).is_some() || self.typedefs.contains_key(name)) =>
                {
                    if let Expr::Ident(name) = &**inner {
                        let size = match self.class_size(name) {
                            Some(size) => size,
                            None => self.size_of_ty(&Type::named(name, Span::default())),
                        };
                        let _ = writeln!(self.out, "  mov rax, {}", size);
                        return;
                    }
                }
                None if matches!(&**inner, Expr::Ident(name) if self.class_size(name).is_some()) => {
                    let size = self
                        .class_size(match &**inner {
                            Expr::Ident(name) => name,
                            _ => unreachable!(),
                        })
                        .unwrap_or(0);
                    let _ = writeln!(self.out, "  mov rax, {}", size);
                }
                None => self.error(
                    Span::default(),
                    format!(
                        "sizeof of this expression needs a type the backend cannot resolve yet: {}",
                        expr_shape(inner)
                    ),
                ),
            },
            Expr::Index { .. } => {
                // An element that is itself an array is a row, and a row is its own
                // address: `P g[2][3]; P *row = g[1];` loaded the first field of
                // `g[1][0]` as if it were a pointer, so `row[2].y` read through 0 and
                // segfaulted. The element's dimensions are what tell it apart from a
                // plain element, which is a load.
                let is_row = self
                    .expr_type(expr)
                    .map(|t| t.array.is_some() || !t.more.is_empty())
                    .unwrap_or(false);
                if is_row {
                    self.lvalue_addr(expr);
                    return;
                }
                let size = self.expr_type(expr).map(|t| size_of(&t)).unwrap_or(8);
                // A four-byte load is signed or unsigned by its own type: reading
                // `U32 v=4000000000` with a sign extension gave -294967296, and a
                // switch on it matched no case at all.
                let unsigned = self
                    .expr_type(expr)
                    .map(|t| {
                        matches!(t.base.as_str(), "U8" | "U16" | "U32" | "U64" | "Bool")
                    })
                    .unwrap_or(false);
                if self.lvalue_addr(expr) {
                    if size == 1 {
                        if unsigned {
                            self.out.push_str("  movzx rax, byte ptr [rax]\n");
                        } else {
                            self.out.push_str("  movsx rax, byte ptr [rax]\n");
                        }
                    } else if size == 2 {
                        if unsigned {
                            self.out.push_str("  movzx rax, word ptr [rax]\n");
                        } else {
                            self.out.push_str("  movsx rax, word ptr [rax]\n");
                        }
                    } else if size == 4 {
                        if unsigned {
                            self.out.push_str("  mov eax, dword ptr [rax]\n");
                        } else {
                            self.out.push_str("  movsxd rax, dword ptr [rax]\n");
                        }
                    } else {
                        self.out.push_str("  mov rax, [rax]\n");
                    }
                }
            }
            Expr::Ident(name) => {
                if let Some(off) = self.local(name) {
                    // An array name decays to its address; a scalar is a load.
                    let is_array = self
                        .types
                        .get(name)
                        .map(|t| t.array.is_some())
                        .unwrap_or(false);
                    if is_array {
                        let _ = writeln!(self.out, "  lea rax, [rbp{}]", off);
                    } else {
                        // A narrow local is read at its own width. Reading a whole word
                        // picked up the slot's upper bytes: `I32 i=2147483647; i=i+1;`
                        // then compared positive, because only the low four bytes had
                        // been written and the old high half was still there.
                        let (size, unsigned) = self
                            .types
                            .get(name)
                            .map(|t| {
                                (
                                    self.size_of_ty(t),
                                    matches!(t.base.as_str(), "U8" | "U16" | "U32" | "Bool"),
                                )
                            })
                            .unwrap_or((8, false));
                        match (size, unsigned) {
                            (1, true) => {
                                let _ = writeln!(self.out, "  movzx rax, byte ptr [rbp{}]", off);
                            }
                            (1, false) => {
                                let _ = writeln!(self.out, "  movsx rax, byte ptr [rbp{}]", off);
                            }
                            (2, true) => {
                                let _ = writeln!(self.out, "  movzx rax, word ptr [rbp{}]", off);
                            }
                            (2, false) => {
                                let _ = writeln!(self.out, "  movsx rax, word ptr [rbp{}]", off);
                            }
                            (4, true) => {
                                let _ = writeln!(self.out, "  mov eax, dword ptr [rbp{}]", off);
                            }
                            (4, false) => {
                                let _ = writeln!(self.out, "  movsxd rax, dword ptr [rbp{}]", off);
                            }
                            _ => {
                                let _ = writeln!(self.out, "  mov rax, [rbp{}]", off);
                            }
                        }
                    }
                } else if let Some(segment) = segment_register(name) {
                    // `Fs` is the task the CPU is running, `Gs` its core state.
                    let _ = writeln!(self.out, "  mov rax, qword ptr {}:[0]", segment);
                } else if let Some(value) = self.constants.get(name).copied() {
                    // An enum constant is its number: no storage, no load.
                    let _ = writeln!(self.out, "  mov rax, {}", value);
                } else if self.functions.iter().any(|f| f == name)
                    || self.returns.contains_key(name)
                    || self.prelude_returns.contains_key(name)
                {
                    // A function's name in a value position is its address, which is
                    // how HolyC fills a callback: `draw_it=DrawIt;` needs no `&`.
                    let _ = writeln!(self.out, "  lea rax, [rip+{}]", symbol(name));
                } else if let Some(ty) = self
                    .global_type(name)
                    .or_else(|| self.prelude_globals.get(name))
                    .cloned()
                {
                    // A global lives at a fixed address, so it is reached through
                    // rip. An array name decays to that address; a pointer variable is
                    // a load, and treating it as an address made `*pg` return the
                    // pointer instead of what it points at - a silent wrong answer
                    // with the right shape.
                    if ty.array.is_some() {
                        let _ = writeln!(self.out, "  lea rax, [rip+{}]", symbol(name));
                    } else if size_of(&ty) == 1 {
                        // A byte global is read as a byte: a word load picked up the
                        // neighbouring data and made `U8 g=-1; g==255` false.
                        if matches!(ty.base.as_str(), "U8" | "Bool") {
                            let _ = writeln!(self.out, "  movzx eax, byte ptr [rip+{}]", symbol(name));
                        } else {
                            let _ = writeln!(self.out, "  movsx rax, byte ptr [rip+{}]", symbol(name));
                        }
                    } else if size_of(&ty) == 2 {
                        // Two bytes, extended by the type: a signed `I16` global read
                        // as a word came back positive, so `G<0` was false.
                        if matches!(ty.base.as_str(), "U16" | "Bool") {
                            let _ = writeln!(self.out, "  movzx eax, word ptr [rip+{}]", symbol(name));
                        } else {
                            let _ = writeln!(self.out, "  movsx rax, word ptr [rip+{}]", symbol(name));
                        }
                    } else if size_of(&ty) == 4 {
                        // `U32 g=4000000000;` read with a sign extension became
                        // negative, so a comparison against a large constant was
                        // false: the type decides the extension, not the width.
                        if ty.base == "U32" {
                            let _ = writeln!(self.out, "  mov eax, dword ptr [rip+{}]", symbol(name));
                        } else {
                            let _ = writeln!(self.out, "  movsxd rax, dword ptr [rip+{}]", symbol(name));
                        }
                    } else {
                        let _ = writeln!(self.out, "  mov rax, [rip+{}]", symbol(name));
                    }
                } else {
                    self.error(
                        Span::default(),
                        format!("unknown name {} in the backend", name),
                    );
                    self.out.push_str("  mov rax, 0\n");
                }
            }
            Expr::Unary {
                op: UnOp::AddrOf,
                expr: inner,
            } => {
                // `&F` is the address of a function, which has no storage to take
                // the address of in the usual sense: the name is the address.
                if let Expr::Ident(name) = &**inner {
                    let known = self.functions.iter().any(|f| f == name)
                        || self.returns.contains_key(name)
                        || self.prelude_returns.contains_key(name);
                    if known {
                        // A callee that drops its own arguments cannot be reached through
                        // a pointer: the call site would not know to put them on the stack,
                        // and the callee's return would take bytes off a frame they were
                        // never put on. Its name may not become an address at all, which
                        // keeps that call from existing.
                        if self.argpop.contains_key(name) {
                            self.error(
                                Span::default(),
                                format!(
                                    "the address of `{}` is taken, and that function drops its own arguments: a call through a pointer would not put them on the stack the way its return takes them off",
                                    name
                                ),
                            );
                            return;
                        }
                        let _ = writeln!(self.out, "  lea rax, [rip+{}]", symbol(name));
                        return;
                    }
                }
                self.lvalue_addr(inner);
            }
            Expr::Unary {
                op: UnOp::Deref,
                expr: inner,
            } => {
                // `*(a+1)` on a two-dimensional array is the row, and a row is its
                // address: loading the first element there gave a number that the
                // next `+2` treated as a pointer.
                let pointee_is_row = self
                    .expr_type(inner)
                    .map(|t| t.pointers > 0 && t.array.is_none() && !t.more.is_empty())
                    .unwrap_or(false);
                self.expr(inner);
                if pointee_is_row {
                    return;
                }
                // `*s` on a `U8 *` loads one byte. Reading a whole word walked past
                // the terminator of every string and the loop counted garbage.
                let size = self
                    .expr_type(inner)
                    .map(|mut t| {
                        if t.pointers > 0 {
                            t.pointers -= 1;
                        }
                        t.array = None;
                        self.size_of_ty(&t)
                    })
                    .unwrap_or(8)
                    .max(1);
                let unsigned = self
                    .expr_type(inner)
                    .map(|t| {
                        matches!(t.base.as_str(), "U8" | "U16" | "U32" | "U64" | "Bool")
                    })
                    .unwrap_or(false);
                if size == 1 {
                    if unsigned {
                        self.out.push_str("  movzx rax, byte ptr [rax]\n");
                    } else {
                        self.out.push_str("  movsx rax, byte ptr [rax]\n");
                    }
                } else if size == 2 {
                    if unsigned {
                        self.out.push_str("  movzx rax, word ptr [rax]\n");
                    } else {
                        self.out.push_str("  movsx rax, word ptr [rax]\n");
                    }
                } else if size == 4 {
                    if unsigned {
                        self.out.push_str("  mov eax, dword ptr [rax]\n");
                    } else {
                        self.out.push_str("  movsxd rax, dword ptr [rax]\n");
                    }
                } else {
                    self.out.push_str("  mov rax, [rax]\n");
                }
            }
            // `++x` and `--x` change the value and produce the new one. They are
            // handled before the general unary arm, which evaluates the operand as a
            // value first and would repeat any side effect it has.
            Expr::Unary {
                op: UnOp::PreInc,
                expr: inner,
            } => self.pre_step(inner, 1),
            Expr::Unary {
                op: UnOp::PreDec,
                expr: inner,
            } => self.pre_step(inner, -1),
            Expr::Unary { op, expr } => {
                // A float is stored as its bits, so `-3.7` is the sign bit flipped, not
                // the integer negate of a double's bit pattern. Integer negation there
                // produced a huge number: `x=-3.7` compared as if it were positive.
                let inner_is_float = self
                    .expr_type(expr)
                    .map(|t| t.base == "F64" || t.base == "F32")
                    .unwrap_or(false);
                self.expr(expr);
                match op {
                    UnOp::Neg if inner_is_float => self
                        .out
                        .push_str("  mov rcx, 0x8000000000000000\n  xor rax, rcx\n"),
                    UnOp::Neg => self.out.push_str("  neg rax\n"),
                    UnOp::Pos => {}
                    UnOp::Not => {
                        self.out
                            .push_str("  test rax, rax\n  sete al\n  movzx rax, al\n");
                    }
                    UnOp::BitNot => self.out.push_str("  not rax\n"),
                    UnOp::Deref | UnOp::AddrOf | UnOp::PreInc | UnOp::PreDec => self.error(
                        Span::default(),
                        "this pointer operation is not supported by the backend yet",
                    ),
                }
            }
            // `a ? b : c` is a branch that leaves one of two values in rax. HolyC
            // inherits it from C, the language plan keeps it, and the backend used to
            // refuse it outright.
            Expr::Ternary {
                cond,
                then,
                otherwise,
            } => {
                // A class of nine to sixteen bytes is a value in two words, and each
                // branch has to produce both of them. Loading only the first word left
                // the second field at whatever rdx happened to hold: `t = c ? a : b;`
                // answered 12 for a class whose fields were 1 and 2 only when the
                // fields were read back, and 10 when they were. A class of more than
                // sixteen bytes is an address instead, and loading its first word left
                // the consumer dereferencing a field: `sumb(c?p:q)` segfaulted.
                let ty = self.expr_type(then).filter(|t| t.pointers == 0 && t.array.is_none());
                let two_words = ty
                    .as_ref()
                    .and_then(|t| self.class_size(&t.base))
                    .map(|size| size > 8 && size <= 16)
                    .unwrap_or(false);
                let memory = ty.as_ref().and_then(|t| self.memory_class(t)).is_some();
                // A float on either side makes the whole conditional a float, and the
                // integer branch is converted: `c ? 1 : 2.5` handed the caller an
                // integer, so the double's bits printed as 4612811918334230528.000000,
                // and `c ? 2.5 : 1` printed the integer 1 as a double's bits - 0.000000.
                let float = self.value_is_float(then) == Some(true)
                    || self.value_is_float(otherwise) == Some(true);
                let n = self.next_label();
                self.expr(cond);
                self.out.push_str("  test rax, rax\n");
                let _ = writeln!(self.out, "  je .Lelse{}", n);
                if memory {
                    self.lvalue_from = "ternary-memory";
                    if !self.value_addr(then) {
                        return;
                    }
                } else if two_words && is_addressable(then) {
                    if !self.value_addr(then) {
                        return;
                    }
                    self.out.push_str("  mov rdx, [rax+8]\n  mov rax, [rax]\n");
                } else {
                    self.expr(then);
                    if float && self.value_is_float(then) == Some(false) {
                        let unsigned64 = self
                            .expr_type(then)
                            .map(|t| Self::is_u64(&t))
                            .unwrap_or(false);
                        self.int_to_double(unsigned64);
                        self.out.push_str("  movq rax, xmm0\n");
                    }
                }
                let _ = writeln!(self.out, "  jmp .Lend{}", n);
                let _ = writeln!(self.out, ".Lelse{}:", n);
                if memory {
                    self.lvalue_from = "ternary-memory";
                    if !self.value_addr(otherwise) {
                        return;
                    }
                } else if two_words && is_addressable(otherwise) {
                    if !self.value_addr(otherwise) {
                        return;
                    }
                    self.out.push_str("  mov rdx, [rax+8]\n  mov rax, [rax]\n");
                } else {
                    self.expr(otherwise);
                    if float && self.value_is_float(otherwise) == Some(false) {
                        let unsigned64 = self
                            .expr_type(otherwise)
                            .map(|t| Self::is_u64(&t))
                            .unwrap_or(false);
                        self.int_to_double(unsigned64);
                        self.out.push_str("  movq rax, xmm0\n");
                    }
                }
                let _ = writeln!(self.out, ".Lend{}:", n);
            }
            Expr::Binary { op, lhs, rhs } => {
                // `&&` and `||` are branches, not arithmetic: the right side is not
                // evaluated when the left one already decides the answer. Evaluating
                // both made `0 && (n=5)` set n to 5 anyway, and `1 || (n=5)` did the
                // same - a side effect C never performs, and a wrong answer that
                // looks right until the variable is read.
                if matches!(op, BinOp::And | BinOp::Or) {
                    let n = self.next_label();
                    self.expr(lhs);
                    self.truth_value(lhs);
                    self.out.push_str("  test rax, rax\n");
                    if *op == BinOp::And {
                        let _ = writeln!(self.out, "  je .Lshort{}", n);
                    } else {
                        let _ = writeln!(self.out, "  jne .Lshort{}", n);
                    }
                    self.expr(rhs);
                    self.truth_value(rhs);
                    let _ = writeln!(self.out, "  jmp .Lend{}", n);
                    let _ = writeln!(self.out, ".Lshort{}:", n);
                    if *op == BinOp::And {
                        self.out.push_str("  xor eax, eax\n");
                    } else {
                        self.out.push_str("  mov eax, 1\n");
                    }
                    let _ = writeln!(self.out, ".Lend{}:", n);
                    return;
                }
                let lhs_float = self.value_is_float(lhs) == Some(true);
                let rhs_float = self.value_is_float(rhs) == Some(true);
                let float = lhs_float || rhs_float;
                if float {
                    // An integer next to a float is a value, not a bit pattern: `y*12`
                    // put 12's bits in the register and the multiply read them as a
                    // double, so a program that should have answered 36 answered 0.
                    self.expr(lhs);
                    if self.value_is_float(lhs) == Some(false) {
                        let unsigned64 = self
                            .expr_type(lhs)
                            .map(|t| Self::is_u64(&t))
                            .unwrap_or(false);
                        self.int_to_double(unsigned64);
                        self.out.push_str("  movq rax, xmm0\n");
                    }
                    self.out.push_str("  push rax\n");
                    // The left side waits on the stack while the right one is
                    // evaluated, and if that right side is a call the padding it
                    // computes has to know this slot is there: without the count the
                    // call was aligned to a stack that had already moved, and a
                    // `printf` inside it died on a `movaps`.
                    self.stack_extra += 1;
                    self.expr(rhs);
                    if self.value_is_float(rhs) == Some(false) {
                        let unsigned64 = self
                            .expr_type(rhs)
                            .map(|t| Self::is_u64(&t))
                            .unwrap_or(false);
                        self.int_to_double(unsigned64);
                        self.out.push_str("  movq rax, xmm0\n");
                    }
                    self.out
                        .push_str("  movq xmm1, rax\n  pop rax\n  movq xmm0, rax\n");
                    self.stack_extra -= 1;
                    match op {
                        BinOp::Add => self.out.push_str("  addsd xmm0, xmm1\n"),
                        BinOp::Sub => self.out.push_str("  subsd xmm0, xmm1\n"),
                        BinOp::Mul => self.out.push_str("  mulsd xmm0, xmm1\n"),
                        BinOp::Div => self.out.push_str("  divsd xmm0, xmm1\n"),
                        BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge | BinOp::Eq | BinOp::Ne => {
                            self.out.push_str("  ucomisd xmm0, xmm1\n");
                            // A comparison against a NaN is false in C, whatever the
                            // operator - except `!=`, which is true. `ucomisd` sets ZF,
                            // PF and CF together for an unordered pair, so `setb` and
                            // `sete` answered true: `nan==nan` printed 1 and `nan<1.0`
                            // printed 1. The parity flag is the one that says
                            // "unordered", so the four comparisons that would answer
                            // true for it take it into account. `seta`/`setae` already
                            // answer false for unordered.
                            let seq = match op {
                                BinOp::Lt => "  setb al\n  setnp cl\n  and al, cl\n  movzx rax, al",
                                BinOp::Le => "  setbe al\n  setnp cl\n  and al, cl\n  movzx rax, al",
                                BinOp::Eq => "  sete al\n  setnp cl\n  and al, cl\n  movzx rax, al",
                                BinOp::Ne => "  setne al\n  setp cl\n  or al, cl\n  movzx rax, al",
                                BinOp::Gt => "  seta al\n  movzx rax, al",
                                _ => "  setae al\n  movzx rax, al",
                            };
                            self.out.push_str(seq);
                            self.out.push('\n');
                            return;
                        }
                        // `x % y` on floats is a remainder: x - trunc(x/y)*y. TempleOS
                        // writes `π%(2*π)` and means it, so this is real arithmetic
                        // and not the bit pattern.
                        BinOp::Rem => {
                            self.out.push_str(
                                "  movapd xmm3, xmm0\n  movapd xmm3, xmm0\n  movapd xmm2, xmm0\n  divsd xmm2, xmm1\n  cvttsd2si rax, xmm2\n  cvtsi2sd xmm2, rax\n  mulsd xmm2, xmm1\n  subsd xmm0, xmm2\n  movq rax, xmm3\n  mov rcx, 0x8000000000000000\n  and rax, rcx\n  movq xmm4, rax\n  xorpd xmm5, xmm5\n  cmpeqsd xmm5, xmm0\n  andpd xmm4, xmm5\n  andnpd xmm5, xmm0\n  orpd xmm0, xmm4\n  movq rax, xmm3\n  mov rcx, 0x8000000000000000\n  and rax, rcx\n  movq xmm4, rax\n  xorpd xmm5, xmm5\n  cmpeqsd xmm5, xmm0\n  andpd xmm4, xmm5\n  andnpd xmm5, xmm0\n  orpd xmm0, xmm4\n",
                            );
                        }
                        // A shift or a bit operation on a value typed F64 works on
                        // its 64-bit pattern, which is what TempleOS means when it
                        // shifts a colour or a flag it declared as F64 by accident.
                        BinOp::Shl | BinOp::Shr | BinOp::BitAnd | BinOp::BitOr | BinOp::BitXor => {
                            self.out.push_str("  movq rax, xmm0\n  movq rcx, xmm1\n");
                            match op {
                                BinOp::Shl => self.out.push_str("  shl rax, cl\n"),
                                BinOp::Shr => self.out.push_str("  shr rax, cl\n"),
                                BinOp::BitAnd => self.out.push_str("  and rax, rcx\n"),
                                BinOp::BitOr => self.out.push_str("  or rax, rcx\n"),
                                _ => self.out.push_str("  xor rax, rcx\n"),
                            }
                            return;
                        }
                        // `f && g` is a truth test, not a bit operation: each side
                        // is compared with zero and the two answers combine.
                        BinOp::And | BinOp::Or => {
                            let op_instruction = if matches!(op, BinOp::And) {
                                "and"
                            } else {
                                "or"
                            };
                            self.out.push_str(
                                "  xorpd xmm2, xmm2\n  ucomisd xmm0, xmm2\n  setne al\n  movzx rax, al\n  push rax\n",
                            );
                            self.out
                                .push_str("  ucomisd xmm1, xmm2\n  setne al\n  movzx rax, al\n");
                            self.out.push_str("  pop rcx\n");
                            let _ = writeln!(self.out, "  {} rax, rcx", op_instruction);
                            return;
                        }
                        // `2.0`10` is a real power: the arguments are already in
                        // xmm0 and xmm1, which is where libm's pow takes them, and
                        // it returns in xmm0 as well. `pow` is a real function with
                        // aligned moves in it, so the call keeps rsp sixteen-byte
                        // aligned like every other call this backend emits.
                        BinOp::Pow => {
                            let pad = self.stack_extra % 2;
                            if pad == 1 {
                                self.out.push_str("  sub rsp, 8\n");
                                self.stack_extra += 1;
                            }
                            self.out.push_str(".extern pow\n  call pow\n");
                            if pad == 1 {
                                self.out.push_str("  add rsp, 8\n");
                                self.stack_extra -= 1;
                            }
                        }
                        // Every operator is handled above; the compiler checks that
                        // when the enum grows, which is why there is no catch-all.
                    }
                    self.out.push_str("  movq rax, xmm0\n");
                    return;
                }
                self.expr(lhs);
                self.out.push_str("  push rax\n");
                // As in the float path: the call on the right side needs to know the
                // left side is on the stack, or its alignment pad is one slot off.
                self.stack_extra += 1;
                self.expr(rhs);
                self.out.push_str("  mov rcx, rax\n  pop rax\n");
                self.stack_extra -= 1;
                // `p+2` on an `Item *` moves two Items, not two bytes: the integer side
                // of a pointer sum is scaled by the size of what the pointer points at.
                // Scaling by one byte read the wrong element, silently.
                if matches!(op, BinOp::Add | BinOp::Sub) {
                    let scale = self.pointer_scale(lhs, rhs, *op);
                    if scale > 1 {
                        let _ = writeln!(self.out, "  imul rcx, {}", scale);
                    }
                }
                // `q-p` on two pointers is a count of elements, not of bytes: the
                // difference of the addresses is divided by the size of one element.
                let pointer_difference = *op == BinOp::Sub
                    && self.expr_type(lhs).map(|t| t.pointers > 0).unwrap_or(false)
                    && self.expr_type(rhs).map(|t| t.pointers > 0).unwrap_or(false);
                match op {
                    BinOp::Add => self.out.push_str("  add rax, rcx\n"),
                    BinOp::Sub => {
                        self.out.push_str("  sub rax, rcx\n");
                        if pointer_difference {
                            let size = self
                                .expr_type(lhs)
                                .map(|mut t| {
                                    t.pointers -= 1;
                                    t.array = None;
                                    self.size_of_ty(&t)
                                })
                                .unwrap_or(1)
                                .max(1);
                            if size > 1 {
                                let _ = writeln!(self.out, "  mov rcx, {}", size);
                                self.out.push_str("  cqo\n  idiv rcx\n");
                            }
                        }
                    }
                    BinOp::Mul => self.out.push_str("  imul rax, rcx\n"),
                    BinOp::Div | BinOp::Rem => {
                        // idiv divides rdx:rax, so the sign is extended first and the
                        // quotient lands in rax, the remainder in rdx. An unsigned
                        // divide zeroes rdx instead: a signed one read `(U64)-1/3`
                        // as -1/3 and gave 0 where 6e18 was right.
                        if self.unsigned_binop(lhs, rhs) {
                            self.out.push_str("  xor rdx, rdx\n  div rcx\n");
                        } else {
                            self.out.push_str("  cqo\n  idiv rcx\n");
                        }
                        if *op == BinOp::Rem {
                            self.out.push_str("  mov rax, rdx\n");
                        }
                    }
                    BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge | BinOp::Eq | BinOp::Ne => {
                        self.out.push_str("  cmp rax, rcx\n");
                        // An unsigned comparison reads the high bit as a value, not
                        // as a sign: `(U64)-1 > 0` was false through a signed `setg`.
                        let unsigned = self.unsigned_binop(lhs, rhs);
                        let set = match (op, unsigned) {
                            (BinOp::Lt, false) => "setl",
                            (BinOp::Le, false) => "setle",
                            (BinOp::Gt, false) => "setg",
                            (BinOp::Ge, false) => "setge",
                            (BinOp::Lt, true) => "setb",
                            (BinOp::Le, true) => "setbe",
                            (BinOp::Gt, true) => "seta",
                            (BinOp::Ge, true) => "setae",
                            (BinOp::Eq, _) => "sete",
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
                    BinOp::Shr => {
                        if self.unsigned_binop(lhs, rhs) {
                            self.out.push_str("  shr rax, cl\n");
                        } else {
                            self.out.push_str("  sar rax, cl\n");
                        }
                    }
                    // `2`3` with both operands integers: TempleOS computes the power
                    // in floating point. `SYS_POW` in `Kernel/KMathA.HC` takes the base
                    // in rdx and the exponent in rax as doubles, answers in rax, and
                    // truncates with `FISTTP`; `(2`3)`2` in `Demo/ParenWarn.HC` is 64
                    // for that reason. So the integers are converted, `pow` runs, and
                    // the result comes back truncated toward zero.
                    BinOp::Pow => {
                        let pad = self.stack_extra % 2;
                        if pad == 1 {
                            self.out.push_str("  sub rsp, 8\n");
                            self.stack_extra += 1;
                        }
                        self.out.push_str(
                            "  cvtsi2sd xmm0, rax\n  cvtsi2sd xmm1, rcx\n  .extern pow\n  call pow\n  cvttsd2si rax, xmm0\n",
                        );
                        if pad == 1 {
                            self.out.push_str("  add rsp, 8\n");
                            self.stack_extra -= 1;
                        }
                    }
                }
                // A 32-bit operation happens at 32 bits in C, so the result has to be
                // cut back before anything wider reads it: `U32 a=4000000000,b=1000000000;
                // I64 c=a+b;` is 705032704, not 5e9, and an `I32` sum wraps to a
                // negative. The wider side decides, which is the rule expr_type
                // already uses for the operator's own type.
                if !matches!(
                    op,
                    BinOp::Lt
                        | BinOp::Le
                        | BinOp::Gt
                        | BinOp::Ge
                        | BinOp::Eq
                        | BinOp::Ne
                        | BinOp::And
                        | BinOp::Or
                ) {
                    let node = Expr::Binary {
                        op: *op,
                        lhs: lhs.clone(),
                        rhs: rhs.clone(),
                    };
                    match self.expr_type(&node).map(|t| t.base) {
                        Some(name) if name == "I32" => {
                            self.out.push_str("  movsxd rax, eax\n");
                        }
                        Some(name) if name == "U32" => {
                            self.out.push_str("  mov eax, eax\n");
                        }
                        _ => {}
                    }
                }
            }
            Expr::Assign { op, lhs, rhs } => {
                if std::env::var("HOLYC_DEBUG_ASSIGN").is_ok() {
                    eprintln!("assign in {}: lhs={:?}", self.current, lhs);
                }
                // One path for every lvalue: compute the address, keep it on the
                // stack, evaluate the value, store through the address. The size of
                // the store comes from the lvalue's type.
                let lhs_type = self.expr_type(lhs);
                let size = lhs_type.as_ref().map(|t| self.size_of_ty(t)).unwrap_or(8);
                // `q=Make(20,22)`: a class of nine to sixteen bytes arrives in rax:rdx
                // and both words have to be stored, or the second field never lands.
                let words = lhs_type.as_ref().map(|t| self.param_words(t)).unwrap_or(1);
                self.lvalue_from = "assign";
                if !self.lvalue_addr(lhs) {
                    return;
                }
                self.out.push_str("  push rax\n");
                self.stack_extra += 1;
                let rhs_mem = self.expr_type(rhs).and_then(|t| self.memory_class(&t));
                let lhs_mem = lhs_type.as_ref().and_then(|t| self.memory_class(t));
                if std::env::var("HOLYC_DEBUG_MEMASSIGN").is_ok() && rhs_mem.is_some() {
                    eprintln!(
                        "mem-assign in {} op={:?} lhs={:?} rhs={:?} lhs_type={:?} rhs_type={:?} rhs_mem={:?} sizes={:?}",
                        self.current,
                        op,
                        lhs,
                        rhs,
                        lhs_type,
                        self.expr_type(rhs),
                        rhs_mem,
                        self.expr_type(rhs).map(|t| (t.base.clone(), self.sizes.get(&t.base).copied()))
                    );
                }
                // A class whose size is not one of the widths a register store
                // writes - `class T{U8 a,b,c;}` is three bytes - was copied as a
                // whole word: `arr[1]=arr[2]` wrote eight bytes and clobbered the
                // five after it, so the next element's fields turned to zeros. The
                // copy is by size, byte for byte, the way `copy_mem` writes a class
                // of more than sixteen bytes.
                let class_copy = lhs_type.as_ref().and_then(|t| {
                    if t.pointers == 0 && t.array.is_none() && !is_builtin_name(&t.base) {
                        self.class_size(&t.base)
                    } else {
                        None
                    }
                });
                if let Some(class_size) = class_copy {
                    if *op == AssignOp::Assign
                        && class_size != 1
                        && class_size != 2
                        && class_size != 4
                        && class_size != 8
                        && class_size <= 16
                    {
                        if is_addressable(rhs) {
                            if !self.value_addr(rhs) {
                                return;
                            }
                        } else {
                            // A call that returns a class hands its value back in
                            // rax, and in rax:rdx above eight bytes. Spill it and
                            // copy from there, so the byte count is the class's.
                            self.expr(rhs);
                            let slot = self.mem_temp(class_size);
                            let _ = writeln!(self.out, "  mov [rbp{}], rax", slot);
                            if class_size > 8 {
                                let _ = writeln!(self.out, "  mov [rbp{}], rdx", slot + 8);
                            }
                            let _ = writeln!(self.out, "  lea rax, [rbp{}]", slot);
                        }
                        self.out.push_str("  mov rcx, [rsp]\n");
                        self.copy_mem(("rcx", 0), ("rax", 0), class_size);
                        self.out.push_str("  add rsp, 8\n");
                        // The assignment's own value is the class that was assigned,
                        // which is what a chain reads: `c = d = e = mk(5,6);` left
                        // rax holding the address of the copy's temporary, so `c`
                        // received that address's bytes and the chain broke.
                        if class_size > 8 {
                            self.out.push_str("  mov rdx, [rax+8]\n  mov rax, [rax]\n");
                        } else {
                            self.out.push_str("  mov rax, [rax]\n");
                        }
                        self.stack_extra -= 1;
                        return;
                    }
                }
                if let Some(size) = rhs_mem {
                    if lhs_mem.is_none() {
                        self.error(
                            Span::default(),
                            "a class of more than sixteen bytes cannot be assigned to a smaller target",
                        );
                        return;
                    }
                    if *op == AssignOp::Assign {
                        self.lvalue_from = "assign-memory";
                        if !self.value_addr(rhs) {
                            return;
                        }
                        self.out.push_str("  mov rcx, [rsp]\n");
                        self.copy_mem(("rcx", 0), ("rax", 0), size);
                        self.out.push_str("  add rsp, 8\n");
                        self.stack_extra -= 1;
                        return;
                    }
                    self.error(
                        Span::default(),
                        "a compound assignment on a class of more than sixteen bytes is not supported yet",
                    );
                    return;
                }
                if let Some(size) = lhs_mem {
                    self.error(
                        Span::default(),
                        format!("a class of {} bytes cannot be assigned from a single value", size),
                    );
                    return;
                }
                if words == 2 && *op == AssignOp::Assign {
                    // A class of nine to sixteen bytes is two words, and both have to
                    // be read from the source: storing rdx without loading it wrote
                    // whatever the last instruction happened to leave there, so
                    // `b=a` left `b.y` wrong while `b.x` looked right.
                    if is_addressable(rhs) {
                        if !self.value_addr(rhs) {
                            return;
                        }
                        self.out.push_str("  mov rdx, [rax+8]\n  mov rax, [rax]\n");
                    } else {
                        self.expr(rhs);
                    }
                    self.out.push_str(
                        "  mov rcx, [rsp]\n  mov [rcx], rax\n  mov [rcx+8], rdx\n  add rsp, 8\n",
                    );
                    self.stack_extra -= 1;
                    return;
                }
                self.expr(rhs);
                if *op == AssignOp::Assign {
                    let from = self.value_is_float(rhs);
                    let to = lhs_type
                        .as_ref()
                        .map(|t| t.pointers == 0 && (t.base == "F64" || t.base == "F32"));
                    self.convert_value(from, to);
                }
                // A float compound step is float arithmetic. `s+=0.5` added the bits
                // of 0.5 to the bits of s: the first step worked only because 0.0 is
                // all zeros, and the second answered 0 where 2.0 was right.
                let float_step = *op != AssignOp::Assign
                    && lhs_type
                        .as_ref()
                        .map(|t| t.pointers == 0 && (t.base == "F64" || t.base == "F32"))
                        .unwrap_or(false)
                    && matches!(
                        op,
                        AssignOp::Add
                            | AssignOp::Sub
                            | AssignOp::Mul
                            | AssignOp::Div
                            | AssignOp::Rem
                    );
                if float_step {
                    if self.value_is_float(rhs) == Some(false) {
                        self.out
                            .push_str("  cvtsi2sd xmm0, rax\n  movq rax, xmm0\n");
                    }
                    self.out.push_str(
                        "  mov rcx, rax\n  mov rax, [rsp]\n  mov rax, [rax]\n  movq xmm0, rax\n  movq xmm1, rcx\n",
                    );
                    match op {
                        AssignOp::Add => self.out.push_str("  addsd xmm0, xmm1\n"),
                        AssignOp::Sub => self.out.push_str("  subsd xmm0, xmm1\n"),
                        AssignOp::Mul => self.out.push_str("  mulsd xmm0, xmm1\n"),
                        AssignOp::Div => self.out.push_str("  divsd xmm0, xmm1\n"),
                        _ => self.out.push_str(
                            "  movapd xmm3, xmm0\n  movapd xmm3, xmm0\n  movapd xmm2, xmm0\n  divsd xmm2, xmm1\n  cvttsd2si rax, xmm2\n  cvtsi2sd xmm2, rax\n  mulsd xmm2, xmm1\n  subsd xmm0, xmm2\n  movq rax, xmm3\n  mov rcx, 0x8000000000000000\n  and rax, rcx\n  movq xmm4, rax\n  xorpd xmm5, xmm5\n  cmpeqsd xmm5, xmm0\n  andpd xmm4, xmm5\n  andnpd xmm5, xmm0\n  orpd xmm0, xmm4\n  movq rax, xmm3\n  mov rcx, 0x8000000000000000\n  and rax, rcx\n  movq xmm4, rax\n  xorpd xmm5, xmm5\n  cmpeqsd xmm5, xmm0\n  andpd xmm4, xmm5\n  andnpd xmm5, xmm0\n  orpd xmm0, xmm4\n",
                        ),
                    }
                    self.out.push_str("  movq rax, xmm0\n");
                } else if *op != AssignOp::Assign {
                    self.out.push_str("  mov rcx, rax\n  mov rax, [rsp]\n");
                    // `p+=2` on a pointer moves two elements, not two bytes: the
                    // compound path added the number as it stood, so `p+=2` on an
                    // `I64 *` landed inside the first element and read a zero.
                    let unsigned = self.unsigned_types(
                        lhs_type.as_ref(),
                        self.expr_type(rhs).as_ref(),
                    );
                    if matches!(op, AssignOp::Add | AssignOp::Sub) {
                        let step = if *op == AssignOp::Add {
                            BinOp::Add
                        } else {
                            BinOp::Sub
                        };
                        let scale = self.pointer_scale(lhs, rhs, step);
                        if scale > 1 {
                            let _ = writeln!(self.out, "  imul rcx, {}", scale);
                        }
                    }
                    if size == 1 {
                        if unsigned {
                            self.out.push_str("  movzx rax, byte ptr [rax]\n");
                        } else {
                            self.out.push_str("  movsx rax, byte ptr [rax]\n");
                        }
                    } else if size == 2 {
                        if unsigned {
                            self.out.push_str("  movzx rax, word ptr [rax]\n");
                        } else {
                            self.out.push_str("  movsx rax, word ptr [rax]\n");
                        }
                    } else if size == 4 {
                        if unsigned {
                            self.out.push_str("  mov eax, dword ptr [rax]\n");
                        } else {
                            self.out.push_str("  movsxd rax, dword ptr [rax]\n");
                        }
                    } else {
                        self.out.push_str("  mov rax, [rax]\n");
                    }
                    match op {
                        AssignOp::Add => self.out.push_str("  add rax, rcx\n"),
                        AssignOp::Sub => self.out.push_str("  sub rax, rcx\n"),
                        AssignOp::Mul => self.out.push_str("  imul rax, rcx\n"),
                        // The divisor and the shift count are both in rcx, which
                        // the store path reloads afterwards, so clobbering it is
                        // free.
                        AssignOp::Div => {
                            if unsigned {
                                self.out.push_str("  xor rdx, rdx\n  div rcx\n");
                            } else {
                                self.out.push_str("  cqo\n  idiv rcx\n");
                            }
                        }
                        AssignOp::Rem => {
                            if unsigned {
                                self.out.push_str("  xor rdx, rdx\n  div rcx\n  mov rax, rdx\n");
                            } else {
                                self.out.push_str("  cqo\n  idiv rcx\n  mov rax, rdx\n");
                            }
                        }
                        AssignOp::Shl => self.out.push_str("  shl rax, cl\n"),
                        AssignOp::Shr => {
                            if unsigned {
                                self.out.push_str("  shr rax, cl\n");
                            } else {
                                self.out.push_str("  sar rax, cl\n");
                            }
                        }
                        AssignOp::BitAnd => self.out.push_str("  and rax, rcx\n"),
                        AssignOp::BitOr => self.out.push_str("  or rax, rcx\n"),
                        AssignOp::BitXor => self.out.push_str("  xor rax, rcx\n"),
                        AssignOp::Assign => {}
                    }
                }
                self.out.push_str("  pop rcx\n");
                self.stack_extra -= 1;
                if size == 1 {
                    self.out.push_str("  mov byte ptr [rcx], al\n");
                } else if size == 2 {
                    self.out.push_str("  mov word ptr [rcx], ax\n");
                } else if size == 4 {
                    self.out.push_str("  mov dword ptr [rcx], eax\n");
                } else {
                    self.out.push_str("  mov [rcx], rax\n");
                }
            }
            Expr::Call { callee, args } => {
                // `FileFind("~/x",,FUF_JUST_DIRS)` leaves an argument out on
                // purpose, and the declaration says what it is. Filling only these
                // holes keeps the call's arity - and so the ABI - exactly as the
                // source wrote it; a trailing argument left out is a different
                // question, measured in the README and not done here.
                let mut filled: Vec<Expr> = args.clone();
                let mut trailing_filled = 0usize;
                let mut trailing_kept = 0usize;
                let mut hole_filled = 0usize;
                let mut hole_kept = 0usize;
                if let Expr::Ident(name) = &**callee {
                    if let Some(params) = self.signatures.get(name).cloned() {
                        for (index, arg) in args.iter().enumerate() {
                            if !matches!(arg, Expr::Missing) {
                                continue;
                            }
                            match self.default_for(name, index) {
                                Some(value) => {
                                    filled[index] = value;
                                    hole_filled += 1;
                                }
                                None => hole_kept += 1,
                            }
                        }
                        // A trailing argument the caller leaves out takes the
                        // declaration's default as well, but only up to the first
                        // default that cannot be pasted here: past that the arity
                        // stays exactly as the source wrote it.
                        if params.len() > filled.len() && !self.signature_conflict.contains(name) {
                            for index in filled.len()..params.len() {
                                match self.default_for(name, index) {
                                    Some(value) => {
                                        filled.push(value);
                                        trailing_filled += 1;
                                    }
                                    None => {
                                        trailing_kept += 1;
                                        break;
                                    }
                                }
                            }
                        }
                    }
                }
                if std::env::var("HOLYC_DEBUG_TRAILING").is_ok() {
                    if trailing_filled > 0 || trailing_kept > 0 {
                        eprintln!("TRAILING {} filled {} kept", trailing_filled, trailing_kept);
                    }
                    if hole_filled > 0 || hole_kept > 0 {
                        eprintln!("HOLE {} filled {} kept", hole_filled, hole_kept);
                    }
                }
                // A `...` function's extra arguments travel as a count and an array the
                // caller builds: HolyC binds them in the body as `argc` and `argv`
                // without the source declaring anything. The array lives in a frame
                // temporary of eight bytes per argument, and the two values are passed
                // as two more arguments so the ordinary register and stack machinery
                // places them.
                let mut built: Vec<Expr> = filled.clone();
                if let Expr::Ident(name) = &**callee {
                    if self.vararg_fns.contains(name) {
                        let declared = self.signatures.get(name).map(|p| p.len()).unwrap_or(0);
                        let extra = built.len().saturating_sub(declared);
                        self.array_slots += 1;
                        let array = format!("$argv{}_{}", name, self.array_slots);
                        self.slot_sized(&array, 8 * extra.max(1) as i64);
                        let base = self.local(&array).unwrap_or(0);
                        for k in 0..extra {
                            let arg = &built[declared + k];
                            // A `...` function's extras are eight-byte words, and a
                            // class is one only when it is exactly eight bytes: the
                            // kernel passes `CDate` (`{U32 time; I32 date;}`, 8 bytes)
                            // through `Print` all the time, and that is the value's own
                            // bits in one word. A wider class has no word to pass -
                            // `F(1,p)` for a two-word class wrote the first word and
                            // left the second to whatever followed it, so `argv[1]` read
                            // past the array - and refusing it is the honest answer.
                            if let Some(ty) = self.expr_type(arg) {
                                if ty.pointers == 0
                                    && ty.array.is_none()
                                    && self
                                        .class_size(&ty.base)
                                        .map(|size| size != 8)
                                        .unwrap_or(false)
                                {
                                    self.error(
                                        Span::default(),
                                        format!(
                                            "a {} cannot be passed through a `...` function: its extra arguments are eight-byte words",
                                            ty.base
                                        ),
                                    );
                                    continue;
                                }
                            }
                            self.expr(arg);
                            let _ = writeln!(self.out, "  mov [rbp{}], rax", base + 8 * k as i32);
                        }
                        built.truncate(declared);
                        built.push(Expr::Int(extra as i64));
                        built.push(Expr::Unary {
                            op: UnOp::AddrOf,
                            expr: Box::new(Expr::Ident(array)),
                        });
                    }
                }
                let args = &built;
                // `ToI64(x)`, `ToF64(x)` and the rest are HolyC's casts written as
                // calls. They are the compiler's own, not functions the program
                // declares, so they are folded here instead of being emitted as a call
                // to a name the linker has never heard of.
                if let Some(width) = match &**callee {
                    Expr::Ident(name) => conversion_width(name),
                    _ => None,
                } {
                    if args.len() == 1 {
                        self.expr(&args[0]);
                        let from_float = self
                            .expr_type(&args[0])
                            .map(|t| t.base == "F64" || t.base == "F32")
                            .unwrap_or(false);
                        match width {
                            Conversion::Float => {
                                if !from_float {
                                    self.out
                                        .push_str("  cvtsi2sd xmm0, rax\n  movq rax, xmm0\n");
                                }
                            }
                            Conversion::Int(bytes) => {
                                if from_float {
                                    self.out
                                        .push_str("  movq xmm0, rax\n  cvttsd2si rax, xmm0\n");
                                }
                                if bytes < 8 {
                                    // A narrower result keeps its low bits, the way a
                                    // C cast to that width does.
                                    let mask: u64 = if bytes == 1 { 0xFF } else { 0xFFFF };
                                    let _ = writeln!(self.out, "  and rax, {}", mask);
                                }
                            }
                        }
                        return;
                    }
                }
                // A direct call to `printf` is the print statement spelled out. It
                // is the one C variadic this backend already depends on, so a call
                // written as `printf("v=%f\\n", d)` places its arguments here
                // instead of stopping with "unknown name printf in the backend".
                if let Expr::Ident(name) = &**callee {
                    if name == "printf"
                        && !self.functions.iter().any(|f| f == name)
                        && !self.returns.contains_key(name)
                        && !self.prelude_returns.contains_key(name)
                    {
                        self.variadic_print_call(args);
                        return;
                    }
                }
                // A call through a function pointer: the address is computed first
                // and kept on the stack while the arguments are evaluated, then
                // called through a register the argument loads cannot clobber.
                // A name that is a function here is a direct call; a name that is a
                // variable holding a function's address is an indirect one.
                let direct = match &**callee {
                    Expr::Ident(name) => {
                        // `offset(Class.field)` is HolyC's own operator, not a
                        // function the program declares, so it counts as direct.
                        name == "offset"
                            || self.functions.iter().any(|f| f == name)
                            || self.returns.contains_key(name)
                            || self.prelude_returns.contains_key(name)
                    }
                    _ => false,
                };
                if !direct {
                    const INDIRECT_REGS: [&str; 6] = ["rdi", "rsi", "rdx", "rcx", "r8", "r9"];
                    // A class by value takes two registers here as it does in a direct
                    // call: `f(q)` through a function pointer returned 204 for 42 when
                    // only the first word was passed. A class of more than sixteen
                    // bytes goes on the stack and takes no register, as it does in a
                    // direct call: `g(b)` returned 9 for 6 before this.
                    // A call through a pointer to a `...` function builds the count
                    // and the array exactly as a direct call does; the parameter list
                    // is the one the declarator wrote, found by the pointer's type.
                    let mut built: Vec<Expr> = args.clone();
                    if let Some(sig) = self.expr_type(callee).and_then(|t| self.fn_sigs.get(&t).cloned()) {
                        if sig.varargs {
                            let declared = sig.params.len();
                            let extra = built.len().saturating_sub(declared);
                            self.array_slots += 1;
                            let array = format!("$argvp{}", self.array_slots);
                            self.slot_sized(&array, 8 * extra.max(1) as i64);
                            let base = self.local(&array).unwrap_or(0);
                            for k in 0..extra {
                                self.expr(&built[declared + k]);
                                let _ = writeln!(self.out, "  mov [rbp{}], rax", base + 8 * k as i32);
                            }
                            built.truncate(declared);
                            built.push(Expr::Int(extra as i64));
                            built.push(Expr::Unary {
                                op: UnOp::AddrOf,
                                expr: Box::new(Expr::Ident(array)),
                            });
                        }
                    }
                    let args = &built;
                    let words: Vec<usize> = args
                        .iter()
                        .map(|arg| match arg {
                            // `*p` on a class pointer is a class lvalue like a name, a
                            // field or an element, and it takes the same two registers:
                            // a call through a pointer passed one word for a class and
                            // the callee read its second field out of whatever was left.
                            Expr::Ident(_)
                            | Expr::Member { .. }
                            | Expr::Index { .. }
                            | Expr::Unary {
                                op: UnOp::Deref, ..
                            } => {
                                let ty = self.expr_type(arg);
                                ty.map(|t| self.param_words(&t)).unwrap_or(1)
                            }
                            // A call that returns a class of nine to sixteen bytes
                            // hands it back in two registers, and a call through a
                            // pointer passes both: `fp(mk(7))` printed 222 where C
                            // prints 71 when only the first word travelled.
                            Expr::Call { .. } => {
                                let ty = self.expr_type(arg);
                                ty.map(|t| self.param_words(&t)).unwrap_or(1)
                            }
                            _ => 1,
                        })
                        .collect();
                    let mem: Vec<Option<i64>> = args
                        .iter()
                        .map(|arg| self.expr_type(arg).and_then(|t| self.memory_class(&t)))
                        .collect();
                    // A call through a function pointer that returns a class of more
                    // than sixteen bytes takes a hidden pointer first, in rdi, to
                    // write the result through - the same convention the direct call
                    // uses. The return type comes from the pointer's target.
                    let ret_mem = self
                        .expr_type(callee)
                        .filter(|t| t.pointers == 1 && t.array.is_none())
                        .and_then(|t| {
                            self.memory_class(&Type {
                                pointers: 0,
                                ..t
                            })
                        });
                    let ret_slot = ret_mem.map(|size| self.mem_temp(size));
                    // The two register files are counted apart here as they are in a
                    // direct call: a float takes the next xmm register whatever the
                    // integer registers are doing.
                    let arg_ty: Vec<Option<Type>> =
                        args.iter().map(|a| self.expr_type(a)).collect();
                    // The C ABI converts an argument to the parameter's type at the
                    // call, and a function pointer carries the list that says what
                    // those types are: `F64 (*dp)(F64,F64)=dadd; dp(7,1.25)` handed the
                    // 7 over in an integer register and printed 1.250000 where C prints
                    // 8.250000. The list comes from the pointer's declarator, the same
                    // `FnSigs` entry the `...` pointer path reads.
                    let pty: Vec<Option<Type>> = match self
                        .expr_type(callee)
                        .and_then(|t| self.fn_sigs.get(&t).cloned())
                    {
                        Some(sig) => (0..args.len()).map(|i| sig.params.get(i).cloned()).collect(),
                        None => vec![None; args.len()],
                    };
                    let conv: Vec<ArgConv> = (0..args.len())
                        .map(|i| {
                            if mem[i].is_some() || words[i] != 1 {
                                return ArgConv::None;
                            }
                            let p = match &pty[i] {
                                Some(p) => p,
                                None => return ArgConv::None,
                            };
                            let af = arg_ty[i]
                                .as_ref()
                                .map(|t| self.is_sse_scalar(t))
                                .unwrap_or(false);
                            if Self::ty_is_float(p) {
                                if af {
                                    if Self::is_f32(p) {
                                        ArgConv::Narrow
                                    } else {
                                        ArgConv::None
                                    }
                                } else {
                                    ArgConv::IntToFloat(
                                        Self::is_f32(p),
                                        arg_ty[i].as_ref().map(Self::is_u64).unwrap_or(false),
                                    )
                                }
                            } else if Self::is_int_scalar(p) && af {
                                ArgConv::FloatToInt
                            } else {
                                ArgConv::None
                            }
                        })
                        .collect();
                    let sse_scalar: Vec<bool> = (0..args.len())
                        .map(|i| match conv[i] {
                            ArgConv::IntToFloat(..) => true,
                            ArgConv::FloatToInt => false,
                            _ => arg_ty[i]
                                .as_ref()
                                .map(|t| self.is_sse_scalar(t))
                                .unwrap_or(false),
                        })
                        .collect();
                    let class_words: Vec<Option<Vec<bool>>> = arg_ty
                        .iter()
                        .map(|t| t.as_ref().and_then(|t| self.class_sse_words(t)))
                        .collect();
                    let sse_narrow: Vec<bool> = arg_ty
                        .iter()
                        .map(|t| t.as_ref().map(Self::is_f32).unwrap_or(false))
                        .collect();
                    let mut n = if ret_mem.is_some() { 1 } else { 0 };
                    let mut sse_count = 0usize;
                    let mut spilled = false;
                    let mut spilled_sse = false;
                    let mut on_stack = vec![false; args.len()];
                    let mut stack_words = 0usize;
                    for (i, count) in words.iter().enumerate() {
                        if let Some(size) = mem[i] {
                            on_stack[i] = true;
                            stack_words += ((size + 7) / 8) as usize;
                        } else if sse_scalar[i] {
                            if !spilled_sse && sse_count < 8 {
                                sse_count += 1;
                            } else {
                                spilled_sse = true;
                                on_stack[i] = true;
                                stack_words += 1;
                            }
                        } else {
                            let want_sse = class_words[i]
                                .as_ref()
                                .map(|v| v.iter().filter(|b| **b).count())
                                .unwrap_or(0);
                            let want_int = count - want_sse;
                            let int_ok = want_int == 0
                                || (!spilled && n + want_int <= INDIRECT_REGS.len());
                            let sse_ok =
                                want_sse == 0 || (!spilled_sse && sse_count + want_sse <= 8);
                            if int_ok && sse_ok {
                                n += want_int;
                                sse_count += want_sse;
                            } else {
                                if !int_ok {
                                    spilled = true;
                                }
                                if !sse_ok {
                                    spilled_sse = true;
                                }
                                on_stack[i] = true;
                                stack_words += count;
                            }
                        }
                    }
                    // The address waits in a frame slot: a stack argument now sits
                    // where the old `pop r11` used to find the callee.
                    let slot = self.mem_temp(8);
                    // `(*fp)(x)` is `fp(x)` when `fp` is a function pointer: dereferencing
                    // it gives the function, and a function's value is its address. Emitting
                    // the load read the first eight bytes of the function's own code as an
                    // address and called that - `(*f.fp)(4)` segfaulted. `(*pp)(x)` for a
                    // pointer to a function pointer is not the same: `*pp` is the pointer
                    // itself, so its load stays. The depth tells them apart: a callee's
                    // inner expression one pointer deep is the function pointer, two
                    // deep is a pointer to one.
                    let drop_deref = match &**callee {
                        Expr::Unary {
                            op: UnOp::Deref,
                            expr: inner,
                        } => self
                            .expr_type(inner)
                            .map(|t| t.pointers == 1 && t.array.is_none())
                            .unwrap_or(false),
                        _ => false,
                    };
                    if drop_deref {
                        if let Expr::Unary { expr: inner, .. } = &**callee {
                            self.expr(inner);
                        }
                    } else {
                        self.expr(callee);
                    }
                    let _ = writeln!(self.out, "  mov [rbp{}], rax", slot);
                    let pad = (stack_words + self.stack_extra) % 2;
                    if pad == 1 {
                        self.out.push_str("  sub rsp, 8\n");
                        self.stack_extra += 1;
                    }
                    for i in (0..args.len()).rev() {
                        if !on_stack[i] {
                            continue;
                        }
                        let arg = &args[i];
                        if let Some(size) = mem[i] {
                            self.lvalue_from = "indirect-memory";
                            if !self.value_addr(arg) {
                                return;
                            }
                            for w in (0..((size + 7) / 8)).rev() {
                                let _ = writeln!(self.out, "  push qword ptr [rax+{}]", 8 * w);
                                self.stack_extra += 1;
                            }
                        } else if words[i] == 2 {
                            self.lvalue_from = "indirect-stack";
                            if !self.lvalue_addr(arg) {
                                return;
                            }
                            self.out.push_str("  push qword ptr [rax+8]\n");
                            self.out.push_str("  push qword ptr [rax]\n");
                            self.stack_extra += 2;
                        } else if conv[i] != ArgConv::None {
                            self.expr(arg);
                            match conv[i] {
                                ArgConv::Narrow => self.out.push_str(
                                    "  movq xmm15, rax\n  cvtsd2ss xmm15, xmm15\n  movd eax, xmm15\n  push rax\n",
                                ),
                                ArgConv::IntToFloat(narrow, unsigned64) => {
                                    self.int_to_double_in("xmm15", unsigned64);
                                    if narrow {
                                        self.out
                                            .push_str("  cvtsd2ss xmm15, xmm15\n  movd eax, xmm15\n");
                                    } else {
                                        self.out.push_str("  movq rax, xmm15\n");
                                    }
                                    self.out.push_str("  push rax\n");
                                }
                                ArgConv::FloatToInt => self.out.push_str(
                                    "  movq xmm15, rax\n  cvttsd2si rax, xmm15\n  push rax\n",
                                ),
                                ArgConv::None => {}
                            }
                            self.stack_extra += 1;
                        } else if sse_narrow[i] {
                            self.expr(arg);
                            self.out.push_str(
                                "  movq xmm15, rax\n  cvtsd2ss xmm15, xmm15\n  movd eax, xmm15\n  push rax\n",
                            );
                            self.stack_extra += 1;
                        } else {
                            self.expr(arg);
                            self.out.push_str("  push rax\n");
                            self.stack_extra += 1;
                        }
                    }
                    // The hidden pointer goes in first so that it lands in rdi when
                    // the registers are popped; every argument shifts one along.
                    if let Some(off) = ret_slot {
                        let _ = writeln!(self.out, "  lea rax, [rbp{}]\n  push rax", off);
                        self.stack_extra += 1;
                    }
                    for i in 0..args.len() {
                        if on_stack[i] {
                            continue;
                        }
                        let arg = &args[i];
                        if words[i] == 2 {
                            if is_addressable(arg) {
                                self.lvalue_from = "indirect-call";
                                if !self.lvalue_addr(arg) {
                                    return;
                                }
                                self.out.push_str("  push qword ptr [rax]\n");
                                self.out.push_str("  push qword ptr [rax+8]\n");
                                self.stack_extra += 2;
                            } else {
                                // The value is already in rax:rdx, as in a direct call.
                                self.expr(arg);
                                self.out.push_str("  push rax\n  push rdx\n");
                                self.stack_extra += 2;
                            }
                        } else {
                            self.expr(arg);
                            self.out.push_str("  push rax\n");
                            self.stack_extra += 1;
                        }
                    }
                    let mut pops: Vec<String> = Vec::new();
                    let mut pconv: Vec<ArgConv> = Vec::new();
                    let mut ir = if ret_mem.is_some() { 1 } else { 0 };
                    let mut sr = 0usize;
                    for i in 0..args.len() {
                        if on_stack[i] {
                            continue;
                        }
                        if sse_scalar[i] {
                            pops.push(format!("xmm{}", sr));
                            pconv.push(conv[i]);
                            sr += 1;
                        } else {
                            for w in 0..words[i] {
                                let is_sse = class_words[i]
                                    .as_ref()
                                    .map(|v| v.get(w).copied().unwrap_or(false))
                                    .unwrap_or(false);
                                if is_sse {
                                    pops.push(format!("xmm{}", sr));
                                    pconv.push(ArgConv::None);
                                    sr += 1;
                                } else {
                                    pops.push(INDIRECT_REGS[ir].to_string());
                                    pconv.push(if w == 0 { conv[i] } else { ArgConv::None });
                                    ir += 1;
                                }
                            }
                        }
                    }
                    for (k, dest) in pops.iter().enumerate().rev() {
                        self.stack_extra -= 1;
                        if dest.starts_with("xmm") {
                            match pconv[k] {
                                ArgConv::None => {
                                    let _ = writeln!(self.out, "  pop rax\n  movq {}, rax", dest);
                                }
                                ArgConv::Narrow => {
                                    // C wants a four-byte float in the register for an `F32`.
                                    let _ = writeln!(
                                        self.out,
                                        "  pop rax\n  movq {}, rax\n  cvtsd2ss {}, {}",
                                        dest, dest, dest
                                    );
                                }
                                ArgConv::IntToFloat(narrow, unsigned64) => {
                                    self.out.push_str("  pop rax\n");
                                    self.int_to_double_in(dest, unsigned64);
                                    if narrow {
                                        let _ = writeln!(self.out, "  cvtsd2ss {}, {}", dest, dest);
                                    }
                                }
                                ArgConv::FloatToInt => {
                                    let _ = writeln!(self.out, "  pop rax\n  movq {}, rax", dest);
                                }
                            }
                        } else {
                            match pconv[k] {
                                ArgConv::FloatToInt => {
                                    let _ = writeln!(
                                        self.out,
                                        "  pop rax\n  movq xmm15, rax\n  cvttsd2si {}, xmm15",
                                        dest
                                    );
                                }
                                _ => {
                                    let _ = writeln!(self.out, "  pop {}", dest);
                                }
                            }
                        }
                    }
                    if ret_mem.is_some() {
                        self.out.push_str("  pop rdi\n");
                        self.stack_extra -= 1;
                    }
                    let _ = writeln!(self.out, "  mov r11, [rbp{}]\n  call r11", slot);
                    let ret_ty = self
                        .expr_type(callee)
                        .filter(|t| t.pointers == 1 && t.array.is_none())
                        .map(|t| Type {
                            pointers: 0,
                            ..t
                        });
                    if ret_ty.as_ref().map(|t| self.is_sse_scalar(t)).unwrap_or(false) {
                        if ret_ty.as_ref().map(Self::is_f32).unwrap_or(false) {
                            self.out.push_str("  cvtss2sd xmm0, xmm0\n  movq rax, xmm0\n");
                        } else {
                            self.out.push_str("  movq rax, xmm0\n");
                        }
                    } else if let Some(sw) = ret_ty.as_ref().and_then(|t| self.class_sse_words(t)) {
                        if sw.len() == 2 {
                            match (sw[0], sw[1]) {
                                (false, true) => self.out.push_str("  movq rdx, xmm0\n"),
                                (true, false) => {
                                    self.out.push_str("  movq rdx, rax\n  movq rax, xmm0\n")
                                }
                                (true, true) => {
                                    self.out.push_str("  movq rdx, xmm1\n  movq rax, xmm0\n")
                                }
                                _ => {}
                            }
                        }
                    }
                    // The pad is released too, and it has to be: with a
                    // destination address already on the stack, `pad` can be one
                    // while no argument went there, and leaving it behind made the
                    // assignment pop the padding instead of its own address.
                    if stack_words > 0 || pad == 1 {
                        let _ = writeln!(self.out, "  add rsp, {}", 8 * (stack_words + pad));
                        self.stack_extra -= stack_words + pad;
                    }
                    return;
                }
                let Expr::Ident(name) = &**callee else {
                    self.error(Span::default(), "indirect calls are not supported yet");
                    return;
                };
                // `offset(CSprite.start)` is the field's offset, which the member
                // expression already computes.
                if name == "offset" && args.len() == 1 {
                    self.expr(&args[0]);
                    return;
                }
                const ARG_REGS: [&str; 6] = ["rdi", "rsi", "rdx", "rcx", "r8", "r9"];
                // A class passed by value is not one value: the C ABI gives it as many
                // registers as it has words (two, for a class of nine to sixteen
                // bytes), and past the sixth register the words go on the stack in
                // order. Before this the caller handed over the first word of the class
                // and the callee read the rest out of the saved frame pointer:
                // `Sum(q)` returned 180 for 42.
                // Only a value that *is* the class goes in two registers: a name, a
                // field or an element. `bgr48.r >> 8` is a number that happens to be
                // read out of a class, and reading its type back as the class would
                // hand a plain integer two registers.
                // A class of more than sixteen bytes is passed in memory: the whole
                // object goes on the stack, and it takes no register at all. A call
                // that returns one takes a hidden pointer first, in rdi, to write the
                // result through, and the call's value is the address it filled.
                let ret_mem = self
                    .returns
                    .get(name)
                    .or_else(|| self.prelude_returns.get(name))
                    .cloned()
                    .and_then(|t| self.memory_class(&t));
                let words: Vec<usize> = args
                    .iter()
                    .map(|arg| match arg {
                        // `*p` on a class pointer is a class lvalue like a name, a
                        // field or an element: `sum(*(pv+2))` passed one word where
                        // the class has two, so the callee read its second field out
                        // of whatever rsi held.
                        Expr::Ident(_)
                        | Expr::Member { .. }
                        | Expr::Index { .. }
                        | Expr::Unary {
                            op: UnOp::Deref, ..
                        } => {
                            let ty = self.expr_type(arg);
                            ty.map(|t| self.param_words(&t)).unwrap_or(1)
                        }
                        // A call that returns a class of nine to sixteen bytes hands
                        // its value back in two registers, and passing that result
                        // straight to another call has to hand over both: `take(mk(7))`
                        // sent one word and the callee read the rest out of whatever
                        // rsi happened to hold, which is a silent wrong answer. A
                        // conditional that yields a class is the same value in the same
                        // two registers, and taking it for one word sent `sum(c?a:b)`
                        // the first field and left the second to whatever rsi held.
                        Expr::Call { .. } | Expr::Ternary { .. } => {
                            let ty = self.expr_type(arg);
                            ty.map(|t| self.param_words(&t)).unwrap_or(1)
                        }
                        _ => 1,
                    })
                    .collect();
                let mem: Vec<Option<i64>> = args
                    .iter()
                    .map(|arg| self.expr_type(arg).and_then(|t| self.memory_class(&t)))
                    .collect();
                // Registers: an argument that does not fit in what is left of the six
                // goes on the stack, and so does everything after it. A class in
                // memory never takes a register and never ends that run.
                let arg_ty: Vec<Option<Type>> = args.iter().map(|a| self.expr_type(a)).collect();
                // The C ABI converts an argument to the parameter's type at the
                // call, so both the register file and the value follow the
                // callee's declaration where there is one: `takef(3)` hands over a
                // float, `takeint(1.5)` hands over 1, and `halff(3.0)` hands an
                // `F64` expression to an `F32` parameter as a four-byte float.
                let pty: Vec<Option<Type>> =
                    (0..args.len()).map(|i| self.param_type(name, i)).collect();
                let conv: Vec<ArgConv> = (0..args.len())
                    .map(|i| {
                        if mem[i].is_some() || words[i] != 1 {
                            return ArgConv::None;
                        }
                        let p = match &pty[i] {
                            Some(p) => p,
                            None => return ArgConv::None,
                        };
                        let af = arg_ty[i]
                            .as_ref()
                            .map(|t| self.is_sse_scalar(t))
                            .unwrap_or(false);
                        if Self::ty_is_float(p) {
                            if af {
                                if Self::is_f32(p) {
                                    ArgConv::Narrow
                                } else {
                                    ArgConv::None
                                }
                            } else {
                                ArgConv::IntToFloat(
                                    Self::is_f32(p),
                                    arg_ty[i].as_ref().map(Self::is_u64).unwrap_or(false),
                                )
                            }
                        } else if Self::is_int_scalar(p) && af {
                            ArgConv::FloatToInt
                        } else {
                            ArgConv::None
                        }
                    })
                    .collect();
                let sse_scalar: Vec<bool> = (0..args.len())
                    .map(|i| match conv[i] {
                        ArgConv::IntToFloat(..) => true,
                        ArgConv::FloatToInt => false,
                        _ => arg_ty[i]
                            .as_ref()
                            .map(|t| self.is_sse_scalar(t))
                            .unwrap_or(false),
                    })
                    .collect();
                let class_words: Vec<Option<Vec<bool>>> = arg_ty
                    .iter()
                    .map(|t| t.as_ref().and_then(|t| self.class_sse_words(t)))
                    .collect();
                let mut reg_count = if ret_mem.is_some() { 1 } else { 0 };
                let mut sse_count = 0usize;
                let mut spilled = false;
                let mut spilled_sse = false;
                let mut on_stack = vec![false; args.len()];
                let mut stack_words = 0usize;
                // A callee that ends in `RET1 N` drops its own arguments, the way
                // TempleOS's callers and callees agree on: they arrive on the stack and
                // the return takes them off. Only direct calls can do this - the callee's
                // identity has to be known here - and only single words, because that is
                // what the convention carries.
                if self.argpop.contains_key(name) {
                    for i in 0..args.len() {
                        if mem[i].is_some() || words[i] != 1 || conv[i] != ArgConv::None {
                            self.error(
                                Span::default(),
                                format!(
                                    "the call to `{}` passes an argument this backend cannot put on the stack: `{}` drops its arguments, so every one of them has to be one eight-byte word",
                                    name, name
                                ),
                            );
                            return;
                        }
                        on_stack[i] = true;
                    }
                    stack_words = args.len();
                    self.argpop_call = true;
                }
                for (i, count) in words.iter().enumerate() {
                    if self.argpop_call {
                        break;
                    }
                    if let Some(size) = mem[i] {
                        on_stack[i] = true;
                        stack_words += ((size + 7) / 8) as usize;
                    } else if sse_scalar[i] {
                        // A float takes the next xmm register; past xmm7 it goes on
                        // the stack, and it never falls back to an integer one.
                        if !spilled_sse && sse_count < 8 {
                            sse_count += 1;
                        } else {
                            spilled_sse = true;
                            on_stack[i] = true;
                            stack_words += 1;
                        }
                    } else {
                        let want_sse = class_words[i]
                            .as_ref()
                            .map(|v| v.iter().filter(|b| **b).count())
                            .unwrap_or(0);
                        let want_int = count - want_sse;
                        // The two register files run out independently: seven
                        // integer arguments put the seventh on the stack and leave
                        // the vector registers free for the doubles that follow,
                        // which is what C does. An aggregate that needs a register
                        // from a file with none left goes to memory whole.
                        let int_ok = want_int == 0
                            || (!spilled && reg_count + want_int <= ARG_REGS.len());
                        let sse_ok = want_sse == 0 || (!spilled_sse && sse_count + want_sse <= 8);
                        if int_ok && sse_ok {
                            reg_count += want_int;
                            sse_count += want_sse;
                        } else {
                            if !int_ok {
                                spilled = true;
                            }
                            if !sse_ok {
                                spilled_sse = true;
                            }
                            on_stack[i] = true;
                            stack_words += count;
                        }
                    }
                }
                let pad = (stack_words + self.stack_extra) % 2;
                if pad == 1 {
                    // Keep rsp 16-byte aligned at the call.
                    self.out.push_str("  sub rsp, 8\n");
                    self.stack_extra += 1;
                }
                // Stack arguments, last first, so the first of them ends up lowest.
                for i in (0..args.len()).rev() {
                    if !on_stack[i] {
                        continue;
                    }
                    let arg = &args[i];
                    if let Some(size) = mem[i] {
                        // The object's address, then its words from the top down so
                        // its first word lands at the lowest address.
                        self.lvalue_from = "call-memory";
                        if !self.value_addr(arg) {
                            return;
                        }
                        for w in (0..((size + 7) / 8)).rev() {
                            let _ = writeln!(self.out, "  push qword ptr [rax+{}]", 8 * w);
                            self.stack_extra += 1;
                        }
                    } else if words[i] == 2 {
                        if is_addressable(arg) {
                            self.lvalue_from = "call-stack";
                            if !self.lvalue_addr(arg) {
                                return;
                            }
                            self.out.push_str("  push qword ptr [rax+8]\n");
                            self.out.push_str("  push qword ptr [rax]\n");
                            self.stack_extra += 2;
                        } else {
                            // A class of nine to sixteen bytes that comes back from a
                            // call has no address of its own; it is in rax:rdx. With
                            // the six integer registers already spent, the class goes
                            // on the stack like any other, second word first so the
                            // first lands at the lower address.
                            self.expr(arg);
                            self.out.push_str("  push rdx\n  push rax\n");
                            self.stack_extra += 2;
                        }
                    } else if conv[i] != ArgConv::None {
                        // A converted argument on the stack still occupies a full
                        // eight-byte slot: a double, an integer, or a four-byte
                        // float in the low half of it.
                        self.expr(arg);
                        match conv[i] {
                            ArgConv::Narrow => self.out.push_str(
                                "  movq xmm15, rax\n  cvtsd2ss xmm15, xmm15\n  movd eax, xmm15\n  push rax\n",
                            ),
                            ArgConv::IntToFloat(narrow, unsigned64) => {
                                self.int_to_double_in("xmm15", unsigned64);
                                if narrow {
                                    self.out
                                        .push_str("  cvtsd2ss xmm15, xmm15\n  movd eax, xmm15\n");
                                } else {
                                    self.out.push_str("  movq rax, xmm15\n");
                                }
                                self.out.push_str("  push rax\n");
                            }
                            ArgConv::FloatToInt => self.out.push_str(
                                "  movq xmm15, rax\n  cvttsd2si rax, xmm15\n  push rax\n",
                            ),
                            ArgConv::None => {}
                        }
                        self.stack_extra += 1;
                    } else {
                        self.expr(arg);
                        self.out.push_str("  push rax\n");
                        self.stack_extra += 1;
                    }
                }
                // The words already on the stack are counted while the register
                // arguments are evaluated: an argument can be a call, and
                // `seven(pr(1), 2, 3, 4, 5, 6, 7)` has one word of stack argument
                // pushed before `pr` runs, so `pr` was entered with rsp eight bytes
                // off sixteen and the printf inside it died on an aligned move.
                // The hidden return pointer is pushed before the register arguments,
                // so it is popped last and lands in rdi.
                let ret_slot = ret_mem.map(|size| self.mem_temp(size));
                if let Some(off) = ret_slot {
                    let _ = writeln!(self.out, "  lea rax, [rbp{}]\n  push rax", off);
                    self.stack_extra += 1;
                }
                // Register arguments, pushed in order and popped in reverse, so a
                // nested call cannot clobber one that is already computed.
                for i in 0..args.len() {
                    if on_stack[i] {
                        continue;
                    }
                    let arg = &args[i];
                    if words[i] == 2 {
                        if is_addressable(arg) {
                            self.lvalue_from = "call-reg";
                            if !self.lvalue_addr(arg) {
                                return;
                            }
                            self.out.push_str("  push qword ptr [rax]\n");
                            self.out.push_str("  push qword ptr [rax+8]\n");
                            self.stack_extra += 2;
                        } else {
                            // The value is already in rax:rdx - a call that returns a
                            // class of nine to sixteen bytes leaves it there. Both
                            // words go on the stack, the first one deeper, so the
                            // pops hand them to the registers in order.
                            self.expr(arg);
                            self.out.push_str("  push rax\n  push rdx\n");
                            self.stack_extra += 2;
                        }
                    } else {
                        self.expr(arg);
                        self.out.push_str("  push rax\n");
                        self.stack_extra += 1;
                    }
                }
                // Popped in the reverse of the order they were pushed, so a nested
                // call cannot clobber one already computed: a float lands in the next
                // xmm register, an integer in the next integer one.
                let mut pops: Vec<String> = Vec::new();
                let mut pconv: Vec<ArgConv> = Vec::new();
                let mut ir = if ret_mem.is_some() { 1 } else { 0 };
                let mut sr = 0usize;
                for i in 0..args.len() {
                    if on_stack[i] {
                        continue;
                    }
                    if sse_scalar[i] {
                        pops.push(format!("xmm{}", sr));
                        pconv.push(conv[i]);
                        sr += 1;
                    } else {
                        for w in 0..words[i] {
                            let is_sse = class_words[i]
                                .as_ref()
                                .map(|v| v.get(w).copied().unwrap_or(false))
                                .unwrap_or(false);
                            if is_sse {
                                pops.push(format!("xmm{}", sr));
                                pconv.push(ArgConv::None);
                                sr += 1;
                            } else {
                                pops.push(ARG_REGS[ir].to_string());
                                pconv.push(if w == 0 { conv[i] } else { ArgConv::None });
                                ir += 1;
                            }
                        }
                    }
                }
                for (k, dest) in pops.iter().enumerate().rev() {
                    self.stack_extra -= 1;
                    if dest.starts_with("xmm") {
                        match pconv[k] {
                            ArgConv::None => {
                                let _ = writeln!(self.out, "  pop rax\n  movq {}, rax", dest);
                            }
                            ArgConv::Narrow => {
                                // C wants a four-byte float for an `F32` parameter.
                                let _ = writeln!(
                                    self.out,
                                    "  pop rax\n  movq {}, rax\n  cvtsd2ss {}, {}",
                                    dest, dest, dest
                                );
                            }
                            ArgConv::IntToFloat(narrow, unsigned64) => {
                                self.out.push_str("  pop rax\n");
                                self.int_to_double_in(dest, unsigned64);
                                if narrow {
                                    let _ = writeln!(self.out, "  cvtsd2ss {}, {}", dest, dest);
                                }
                            }
                            ArgConv::FloatToInt => {
                                let _ = writeln!(self.out, "  pop rax\n  movq {}, rax", dest);
                            }
                        }
                    } else {
                        match pconv[k] {
                            ArgConv::FloatToInt => {
                                let _ = writeln!(
                                    self.out,
                                    "  pop rax\n  movq xmm15, rax\n  cvttsd2si {}, xmm15",
                                    dest
                                );
                            }
                            _ => {
                                let _ = writeln!(self.out, "  pop {}", dest);
                            }
                        }
                    }
                }
                if ret_mem.is_some() {
                    self.out.push_str("  pop rdi\n");
                    self.stack_extra -= 1;
                }
                let _ = writeln!(self.out, "  call {}", symbol(name));
                let ret_ty = self
                    .returns
                    .get(name)
                    .or_else(|| self.prelude_returns.get(name))
                    .cloned();
                if ret_ty.as_ref().map(|t| self.is_sse_scalar(t)).unwrap_or(false) {
                    // A function that returns a double hands it back in xmm0; the
                    // rest of this backend keeps a float's bits in rax. An `F32`
                    // comes back as a four-byte float and is widened here.
                    if ret_ty.as_ref().map(Self::is_f32).unwrap_or(false) {
                        self.out.push_str("  cvtss2sd xmm0, xmm0\n  movq rax, xmm0\n");
                    } else {
                        self.out.push_str("  movq rax, xmm0\n");
                    }
                } else if let Some(sw) = ret_ty.as_ref().and_then(|t| self.class_sse_words(t)) {
                    // A two-word class comes back one word per register file. This
                    // backend keeps word 0 in rax and word 1 in rdx.
                    if sw.len() == 2 {
                        match (sw[0], sw[1]) {
                            (false, true) => self.out.push_str("  movq rdx, xmm0\n"),
                            (true, false) => self.out.push_str("  movq rdx, rax\n  movq rax, xmm0\n"),
                            (true, true) => self.out.push_str("  movq rdx, xmm1\n  movq rax, xmm0\n"),
                            _ => {}
                        }
                    }
                }
                // The pad is released too, for the same reason: `pad` can be one
                // with no stack argument, and the assignment below pops its own
                // address off this stack.
                if self.argpop_call {
                    // The callee's own return dropped the arguments; only the alignment
                    // pad this caller pushed is left to release. The count of what this
                    // call held on the stack has to come back to where it was either way,
                    // or the next call pads against a stack that is not there.
                    if pad == 1 {
                        self.out.push_str("  add rsp, 8\n");
                    }
                    self.stack_extra -= stack_words + pad;
                    self.argpop_call = false;
                } else if stack_words > 0 || pad == 1 {
                    let _ = writeln!(self.out, "  add rsp, {}", 8 * (stack_words + pad));
                    self.stack_extra -= stack_words + pad;
                }
                if let Some(off) = ret_slot {
                    let _ = writeln!(self.out, "  lea rax, [rbp{}]", off);
                }
                return;
            }
            // `"value %d\n",x;` is HolyC's print statement: a statement that begins
            // with a string literal prints it with the values that follow.
            Expr::Comma(list) if list.first().and_then(|f| self.print_format(f)).is_some() => {
                // `"" msg,dft;` is HolyC's runtime format: the empty literal in front
                // is what makes the statement a print, and the value after it is the
                // format. Anything that joins a non-empty literal with a value is not
                // a format and is still refused.
                let mut call = vec![self.print_format(&list[0]).unwrap()];
                call.extend(list[1..].iter().cloned());
                self.variadic_print_call(&call);
            }
            // `a, b` runs `a` for its effect and its value is `b`. HolyC uses it
            // in `for` headers and in argument lists, so refusing it cost more
            // constructs than it saved.
            Expr::Comma(list) => {
                if list.is_empty() {
                    self.out.push_str("  mov rax, 0\n");
                } else {
                    for item in &list[..list.len() - 1] {
                        self.expr(item);
                    }
                    self.expr(&list[list.len() - 1]);
                }
            }
            Expr::Postfix { expr, increment } => {
                // `x++` on anything addressable: a local, a global, a field, an
                // element. The value produced is the one before the change.
                let size = self.step_size(expr);
                // The slot is as wide as the variable, which is eight bytes for a
                // pointer; only the step follows the pointee. Using the step as the
                // store width truncated the pointer to a byte.
                let slot = self.expr_type(expr).map(|t| self.size_of_ty(&t)).unwrap_or(8);
                self.lvalue_from = "postfix";
                if !self.lvalue_addr(expr) {
                    return;
                }
                self.out.push_str("  mov rcx, rax\n");
                if slot == 1 {
                    self.out.push_str("  movzx rax, byte ptr [rcx]\n");
                } else if slot == 4 {
                    self.out.push_str("  movsxd rax, dword ptr [rcx]\n");
                } else {
                    self.out.push_str("  mov rax, [rcx]\n");
                }
                let _ = size;
                if *increment {
                    let _ = writeln!(self.out, "  lea rdx, [rax+{}]", size);
                } else {
                    let _ = writeln!(self.out, "  lea rdx, [rax-{}]", size);
                }
                if slot == 1 {
                    self.out.push_str("  mov byte ptr [rcx], dl\n");
                } else if slot == 4 {
                    self.out.push_str("  mov dword ptr [rcx], edx\n");
                } else {
                    self.out.push_str("  mov [rcx], rdx\n");
                }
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
