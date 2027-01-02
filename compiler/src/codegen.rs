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
use crate::token::{Kind, Span, Token};

mod expr;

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

/// How an argument's value has to change to become the parameter's type. The C ABI
/// converts at the call, so an integer handed to a float parameter travels as a
/// float and a float handed to an integer parameter travels as an integer; the
/// alternative is a value the callee reads from a register nobody wrote.
#[derive(Clone, Copy, PartialEq)]
enum ArgConv {
    None,
    /// A float narrowed to a four-byte `F32` parameter.
    Narrow,
    /// An integer converted to a floating parameter: the first flag narrows it to
    /// `F32`, the second converts a `U64` the unsigned way.
    IntToFloat(bool, bool),
    /// A float truncated to an integer parameter.
    FloatToInt,
}

/// One definition of a class name: its fields, and where in the program it came from.
#[derive(Clone, Debug)]
pub struct ClassLayout {
    pub fields: Vec<(String, i64, Type)>,
    /// The item's position in the program, so a use site can be matched to the
    /// definition that was in scope when it was written.
    pub item: usize,
    /// The file the definition came from. A tree defines the same class name in
    /// several files - `MyMass` is seven - and each file means its own.
    pub file: String,
}

/// One declaration of a global name: its type, and the file that wrote it.
#[derive(Clone, Debug)]
pub struct GlobalDecl {
    pub ty: Type,
    pub file: String,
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
    /// Types of locals and parameters, so `a[i]` knows its element size.
    types: std::collections::HashMap<String, Type>,
    /// Types of the file's global variables. Without them `gr.dc2->body` has no
    /// type to read a field from, which was the backend's largest refusal.
    /// Every declaration of each global name, with the file it came from. The same
    /// rule as classes decides which one a use site sees.
    globals: std::collections::HashMap<String, Vec<GlobalDecl>>,
    /// Return types of the file's functions, so a call's result has a type.
    /// Eight-byte pushes the generated code is holding on the stack while an
    /// expression is evaluated - an assignment's destination address, and the
    /// arguments of a variadic call. A `call` needs rsp 16-byte aligned, so the
    /// padding a call emits has to count these: a call whose result is assigned
    /// left rsp 8 off and glibc's `malloc` faulted inside an aligned move.
    stack_extra: usize,
    /// The functions declared with `...`. A call to one of them hands over its extra
    /// arguments as a count and an array the caller builds, which HolyC binds in the
    /// body as `argc` and `argv`.
    vararg_fns: std::collections::HashSet<String>,
    /// The signatures of the function pointers this program declares, keyed by the
    /// declarator's type: a call through a pointer has nowhere else to find its
    /// parameter types, so a `...` pointer could not build its array.
    fn_sigs: crate::ast::FnSigs,
    /// Global initialisers that are not data: `U8 *old_font=text.font;` reads another
    /// global, which HolyC does when the file is loaded. The storage starts as zeros
    /// and the assignment runs in `__toplevel`, in declaration order.
    runtime_inits: Vec<Stmt>,
    /// The file the function being emitted came from. A class name defined in several
    /// files resolves to the definition this file wrote, the same rule the semantic
    /// pass applies.
    current_file: String,
    /// The function that runs the file's top-level statements before it starts, when
    /// there are any and this program has an entry point. HolyC runs top-level code
    /// when the file is loaded; a standalone program's closest moment is the start of
    /// its entry function, so that is where the call is put.
    call_toplevel_in: Option<String>,
    /// Counts the frame temporaries that hold a varargs array, so a call nested in
    /// another call's arguments gets its own and does not overwrite the outer one.
    array_slots: usize,
    returns: std::collections::HashMap<String, Type>,
    /// The prelude's version of each function's parameters. A default written in
    /// another file has that file's macros expanded in it, so it is the copy to use
    /// when this file's own prototype still names a macro it never defined.
    prelude_signatures: std::collections::HashMap<String, Vec<crate::ast::Param>>,
    signature_conflict: std::collections::HashSet<String>,
    signature_alts: std::collections::HashMap<String, Vec<Vec<crate::ast::Param>>>,
    /// Every function's parameters, so an argument the caller left out - HolyC
    /// writes `FileFind("~/x",,FUF_JUST_DIRS)` - can be given the default the
    /// declaration carries instead of a zero.
    signatures: std::collections::HashMap<String, Vec<crate::ast::Param>>,
    /// The type behind each `typedef` name. `sizeof(MyInt)` and a variable of a
    /// typedef'd class need the type the name stands for, and without it the
    /// backend refused the size and read a class as eight bytes.
    typedefs: std::collections::HashMap<String, Type>,
    /// Values of the enum constants in this program. `enum {A=40,B=2}` gives `A`
    /// and `B` no storage and no type of their own: the number is the answer, and
    /// before this the backend called them unknown names.
    constants: std::collections::HashMap<String, i64>,
    /// String literals, emitted once each in .rodata.
    strings: Vec<String>,
    /// Where `break` jumps: the end label of the innermost loop or switch.
    breaks: Vec<usize>,
    /// Where `continue` jumps: the assembler label that starts the next iteration.
    continues: Vec<String>,
    /// Field layout for every class defined in this file: name -> (offset, type).
    /// Every definition of each class name, in the order the program wrote them. A
    /// tree defines the same name in several files - `MyMass` is seven files in the
    /// mirror, `MySpring` six - and each file means its own. The last definition is
    /// the one a use site gets until it can say which file it is in.
    layouts: std::collections::HashMap<String, Vec<ClassLayout>>,
    /// Total size of each class.
    sizes: std::collections::HashMap<String, i64>,
    /// The class each class extends, so a field lookup can walk up.
    parents: std::collections::HashMap<String, Option<String>>,
    /// Types of globals declared elsewhere in the tree. A file compiled on its own
    /// can read `gr.dc2` even though `gr` belongs to another file; these are
    /// lookups only, and the file emits no storage for them.
    prelude_globals: std::collections::HashMap<String, Type>,
    /// Return types of functions declared elsewhere in the tree, for the same
    /// reason.
    prelude_returns: std::collections::HashMap<String, Type>,
    /// A label written in the source, and the unique number its assembler label got.
    /// `PrsExp.HC` writes `start:` in five different functions, and `.Luser_start` in
    /// each of them is one symbol the assembler refuses to see twice.
    /// Which expression asked for an lvalue address, for `HOLYC_DEBUG_ASSIGN`.
    lvalue_from: &'static str,
    user_labels: std::collections::HashMap<String, usize>,
    /// Labels a `goto` has already pointed at, waiting for their definition.
    pending_labels: std::collections::HashSet<usize>,
    user_label_count: usize,
    /// Where a class of more than sixteen bytes comes back: the caller hands the
    /// callee a pointer to write the result through, and it waits here until the
    /// return statement copies the value out.
    hidden_ret: Option<i32>,
    /// Numbers the frame slots this function keeps class temporaries in.
    mem_temps: usize,
    /// How many labels the assembler blocks have named, so each block's labels are its own.
    asm_label_seq: usize,
    /// A naked function: its body is one asm block that builds its own frame, so this
    /// backend writes no prologue and no epilogue for it and the block may move rsp and
    /// rbp. Nothing else may.
    naked: bool,
    /// The naked functions that end in `RET1 N`: their callers put the arguments on the
    /// stack and the callee's return takes them off, which is the convention TempleOS's
    /// own compiler uses for a function with that flag. The value is the N.
    argpop: std::collections::HashMap<String, i64>,
    /// Whether the call being emitted is one of those, so the cleanup after it knows the
    /// arguments are already gone.
    argpop_call: bool,
    /// Whether the block being emitted is a top-level one. The corpus writes its
    /// assembly-only files as one `asm { }` at file scope whose labels are the functions
    /// themselves (`Adam/Gr/GrAsm.HC`), so there a label keeps its own name and is
    /// exported rather than renamed per block.
    toplevel_asm: bool,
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
            types: std::collections::HashMap::new(),
            globals: std::collections::HashMap::new(),
            stack_extra: 0,
            vararg_fns: std::collections::HashSet::new(),
            fn_sigs: crate::ast::FnSigs::default(),
            runtime_inits: Vec::new(),
            current_file: String::new(),
            call_toplevel_in: None,
            array_slots: 0,
            returns: std::collections::HashMap::new(),
            prelude_signatures: std::collections::HashMap::new(),
            signature_conflict: std::collections::HashSet::new(),
            signature_alts: std::collections::HashMap::new(),
            signatures: std::collections::HashMap::new(),
            typedefs: std::collections::HashMap::new(),
            constants: std::collections::HashMap::new(),
            strings: Vec::new(),
            breaks: Vec::new(),
            continues: Vec::new(),
            layouts: std::collections::HashMap::new(),
            sizes: std::collections::HashMap::new(),
            parents: std::collections::HashMap::new(),
            prelude_globals: std::collections::HashMap::new(),
            prelude_returns: std::collections::HashMap::new(),
            lvalue_from: "",
            user_labels: std::collections::HashMap::new(),
            pending_labels: std::collections::HashSet::new(),
            user_label_count: 0,
            hidden_ret: None,
            mem_temps: 0,
            asm_label_seq: 0,
            naked: false,
            argpop: std::collections::HashMap::new(),
            argpop_call: false,
            toplevel_asm: false,
        }
    }

    /// The assembler label a `goto` jumps to: the nearest `label:` of that name written
    /// before it, or a fresh one that the next definition takes over, which is how a
    /// forward `goto` finds its label.
    fn goto_label(&mut self, name: &str) -> usize {
        if let Some(id) = self.user_labels.get(name) {
            return *id;
        }
        self.user_label_count += 1;
        let id = self.user_label_count;
        self.user_labels.insert(name.to_string(), id);
        self.pending_labels.insert(id);
        id
    }

    /// The assembler label for a `label:` written in the source. A name already used in
    /// this function gets a fresh number: `PrsExp.HC` writes `start:` twice inside one
    /// switch, and two `.Luser_start` symbols are one symbol the assembler refuses.
    fn define_label(&mut self, name: &str) -> usize {
        if let Some(id) = self.user_labels.get(name).copied() {
            if self.pending_labels.remove(&id) {
                return id;
            }
        }
        self.user_label_count += 1;
        let id = self.user_label_count;
        self.user_labels.insert(name.to_string(), id);
        id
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

    #[allow(dead_code)]
    fn slot(&mut self, name: &str) -> i32 {
        self.slot_sized(name, 8)
    }

    /// A local's stack slot, at least `size` bytes. An array needs its whole size on
    /// the frame: allocating one word for `I64 v[5]` and writing five elements is how
    /// a compiler produces a program that segfaults.
    /// The size the integer side of a pointer sum has to be scaled by. `p+2` moves two
    /// elements; `2+p` the same; `p-q` on two pointers is a count of elements.
    fn pointer_scale(&self, lhs: &Expr, rhs: &Expr, op: BinOp) -> i64 {
        let element = |ty: Type| -> i64 {
            // An array name decays to a pointer to its element, so `t+1` on `P t[2]`
            // moves one class and not one byte: adding one to an array's address
            // landed inside the first element, and the store through it went there.
            if ty.array.is_some() {
                let mut elem = ty.clone();
                let mut more = elem.more.clone();
                elem.array = if more.is_empty() {
                    None
                } else {
                    Some(more.remove(0))
                };
                elem.more = more;
                return self.size_of_ty(&elem);
            }
            let mut pointee = ty.clone();
            pointee.pointers -= 1;
            pointee.array = None;
            // A pointer whose pointee is a row steps by the row, not by one element:
            // `a+1` on `I64 a[3][4]` moves thirty-two bytes.
            if pointee.pointers == 0 && !pointee.more.is_empty() {
                pointee.array = Some(pointee.more.remove(0));
            }
            self.size_of_ty(&pointee)
        };
        let lhs_type = self.expr_type(lhs);
        let rhs_type = self.expr_type(rhs);
        let is_pointer =
            |ty: &Option<Type>| ty.as_ref().map(|t| t.pointers > 0 || t.array.is_some()).unwrap_or(false);
        // Pointer minus pointer is a difference of addresses, and the caller divides
        // it: that is not this case, so only scale when one side is a pointer.
        if is_pointer(&lhs_type) && !is_pointer(&rhs_type) {
            return element(lhs_type.unwrap());
        }
        if is_pointer(&rhs_type) && !is_pointer(&lhs_type) && op == BinOp::Add {
            return element(rhs_type.unwrap());
        }
        1
    }

    /// Is an operation on these two types unsigned? `U64` wins over a signed side,
    /// which is C's rule; a narrow unsigned next to an `I64` widens to signed. A
    /// pointer is left out: its base name says nothing about the comparison.
    fn unsigned_types(&self, lhs: Option<&Type>, rhs: Option<&Type>) -> bool {
        let class = |t: Option<&Type>| -> u8 {
            match t {
                Some(t) if t.pointers > 0 => 0,
                Some(t) if t.base == "F64" || t.base == "F32" => 3,
                Some(t) if t.base == "U64" => 2,
                Some(t) if matches!(t.base.as_str(), "U32" | "U16" | "U8" | "Bool") => 1,
                _ => 0,
            }
        };
        let (a, b) = (class(lhs), class(rhs));
        if a == 3 || b == 3 {
            return false;
        }
        if a == 2 || b == 2 {
            return true;
        }
        a == 1 && b == 1
    }

    /// Leave 0 or 1 in rax for the truth of a value the caller already evaluated
    /// into rax. A float is a truth test on the value, not on its bits: -0.0 has a
    /// bit set and is false.
    fn truth_value(&mut self, expr: &Expr) {
        let is_float = self
            .expr_type(expr)
            .map(|t| t.pointers == 0 && (t.base == "F64" || t.base == "F32"))
            .unwrap_or(false);
        if is_float {
            self.out.push_str(
                "  movq xmm0, rax\n  xorpd xmm1, xmm1\n  ucomisd xmm0, xmm1\n  setne al\n  setp cl\n  or al, cl\n  movzx rax, al\n",
            );
        } else {
            self.out
                .push_str("  test rax, rax\n  setne al\n  movzx rax, al\n");
        }
    }

    fn unsigned_binop(&self, lhs: &Expr, rhs: &Expr) -> bool {
        let l = self.expr_type(lhs);
        let r = self.expr_type(rhs);
        self.unsigned_types(l.as_ref(), r.as_ref())
    }

    /// The size of a value of this type, class or not, array or not. A class name is
    /// not a size on its own: `Item a[4]` is four of them, and treating it as one
    /// gave a local array of a class eight bytes of stack and wrote over the saved
    /// frame pointer.
    /// Cut a value in rax to the width and signedness of `ty`. A cast to a narrow
    /// integer truncates: `(U8)540` is 28. The same cut applies when the value came
    /// from a float, where it used to be skipped: `(U8)(-2.9)` kept the whole -2
    /// where the same cast of an integer gives 254, and `(U32)(-2.9)` answered -2
    /// where gcc answers 4294967294.
    fn narrow_to(&mut self, ty: &Type) {
        let size = self.size_of_ty(ty);
        let unsigned = matches!(ty.base.as_str(), "U8" | "U16" | "U32" | "U64" | "Bool");
        match (size, unsigned) {
            (1, true) => self.out.push_str("  movzx rax, al\n"),
            (1, false) => self.out.push_str("  movsx rax, al\n"),
            (2, true) => self.out.push_str("  movzx rax, ax\n"),
            (2, false) => self.out.push_str("  movsx rax, ax\n"),
            (4, true) => self.out.push_str("  mov eax, eax\n"),
            (4, false) => self.out.push_str("  movsxd rax, eax\n"),
            _ => {}
        }
    }

    fn size_of_ty(&self, ty: &Type) -> i64 {
        // A typedef name stands for a type, and its size is that type's: reading
        // `typedef I64 MyInt;` as an unknown class gave it eight bytes by luck, and
        // a typedef of a class gave eight where sixteen was right.
        if self.typedefs.contains_key(&ty.base) {
            return self.size_of_ty(&self.resolved(ty));
        }
        if ty.pointers > 0 {
            // An array of pointers is one pointer per element: returning a single
            // pointer's eight bytes for `P *arr[2]` gave the local one slot, so it
            // overlapped the variable before it and `arr[1]` wrote over that
            // variable's first field - a silent wrong answer, not a crash.
            let mut total = 8;
            if let Some(n) = ty.array {
                total *= n.max(1) as i64;
                for d in &ty.more {
                    total *= (*d).max(1) as i64;
                }
            }
            return total;
        }
        // The element size comes from the type without its dimensions: `size_of`
        // multiplies the dimensions in itself, and doing that twice made
        // `I16 elevations[1024][1024]` a two-terabyte global.
        let bare = Type {
            array: None,
            more: Vec::new(),
            ..ty.clone()
        };
        let element = self.class_size(&ty.base).unwrap_or_else(|| size_of(&bare));
        match ty.array {
            // Zero is an array whose length is not a literal yet, and every
            // dimension after the first multiplies in.
            Some(n) => {
                let mut total = element * (n.max(1) as i64);
                for d in &ty.more {
                    total *= (*d).max(1) as i64;
                }
                total
            }
            None => element,
        }
    }

    /// How many argument registers a parameter takes: one for everything the backend
    /// handles, two for a class of nine to sixteen bytes, which the C ABI passes in a
    /// pair of registers.
    fn param_words(&self, ty: &Type) -> usize {
        // An array decays to its address, so `Sum(t,2)` passes one word even when the
        // element is a class: counting the element's two registers made the call hand
        // over the first two fields of `t[0]` as two arguments.
        if ty.pointers > 0 || ty.array.is_some() {
            return 1;
        }
        match self.class_size(&ty.base) {
            Some(size) if size > 8 && size <= 16 => 2,
            _ => 1,
        }
    }

    /// A class of more than sixteen bytes does not fit the two registers the C ABI
    /// gives a small one, so it goes through memory: the caller passes the address of
    /// a copy as an argument, and hands a return a pointer to write through.
    fn memory_class(&self, ty: &Type) -> Option<i64> {
        if ty.pointers > 0 || ty.array.is_some() {
            return None;
        }
        match self.class_size(&ty.base) {
            Some(size) if size > 16 => Some(size),
            _ => None,
        }
    }

    /// Is this a class this backend lays out? A built-in type name is never one, even
    /// when the corpus declares a class by that name: TempleOS's `KernelA.HH` writes
    /// `I64i union I64`, so the class table really does hold an "I64" of several hundred
    /// bytes, and taking it for the type would read a field of it as a class value.
    fn is_class_ty(&self, ty: &Type) -> bool {
        ty.pointers == 0
            && ty.array.is_none()
            && !is_builtin_name(&ty.base)
            && self.layouts.contains_key(&ty.base)
    }

    /// A frame slot for a class a call returns, so the callee has somewhere to write.
    fn mem_temp(&mut self, size: i64) -> i32 {
        self.mem_temps += 1;
        let name = format!("$mem{}", self.mem_temps);
        self.slot_sized(&name, size)
    }

    /// Write zeroes over a frame slot. C zero-fills the rest of an aggregate a brace
    /// initialiser only partly fills, and a frame slot holds whatever was there before,
    /// so a partial list has to say so rather than leave the leftovers to show through.
    fn zero_slot(&mut self, at: i32, size: i64) {
        let mut done = 0i64;
        while done + 8 <= size {
            let _ = writeln!(self.out, "  mov qword ptr [rbp{}], 0", at + done as i32);
            done += 8;
        }
        while done < size {
            let _ = writeln!(self.out, "  mov byte ptr [rbp{}], 0", at + done as i32);
            done += 1;
        }
    }

    /// Store the value the last expression left, into a frame slot, by its width.
    fn store_width(&mut self, at: i32, width: i32) {
        match width {
            1 => {
                let _ = writeln!(self.out, "  mov byte ptr [rbp{}], al", at);
            }
            4 => {
                let _ = writeln!(self.out, "  mov dword ptr [rbp{}], eax", at);
            }
            _ => {
                let _ = writeln!(self.out, "  mov [rbp{}], rax", at);
            }
        }
    }

    /// Store a brace list into the fields of one class at `base`, in order, descending
    /// into a field that is itself a class. `Q q={1,mk(4)};` and `Q r={2,{f(10),f(20)}};`
    /// are both this shape. Answers false for anything it does not write, so the caller
    /// keeps its refusal.
    fn store_fields(&mut self, ty: &Type, list: &[Expr], base: i32) -> bool {
        let layout = match self.fields_of(&ty.base).cloned() {
            Some(layout) => layout,
            None => return false,
        };
        let mut k = 0;
        for (_, foff, fty) in layout.iter() {
            if k >= list.len() {
                return true;
            }
            let dst = base + *foff as i32;
            let is_class = self.is_class_ty(fty);
            if is_class {
                match &list[k] {
                    Expr::Init(inner) => {
                        if !self.store_fields(fty, inner, dst) {
                            return false;
                        }
                    }
                    item => {
                        let is_value = self.expr_type(item).map(|t| self.is_class_ty(&t)).unwrap_or(false);
                        if !is_value {
                            // A scalar in a class field's place fills the field's own scalar
                            // fields in order: `Q q={1,2};` sets `p.a` and leaves `p.b` zero,
                            // which is what C does.
                            let inner = match self.fields_of(&fty.base).cloned() {
                                Some(inner) => inner,
                                None => return false,
                            };
                            for (_, ioff, ity) in inner.iter() {
                                if k >= list.len() {
                                    break;
                                }
                                if ity.pointers == 0
                                    && (ity.array.is_some() || self.is_class_ty(ity))
                                {
                                    return false;
                                }
                                let iw = self.size_of_ty(ity).max(1) as i32;
                                if !matches!(iw, 1 | 4 | 8) {
                                    return false;
                                }
                                self.expr(&list[k]);
                                k += 1;
                                self.store_width(dst + *ioff as i32, iw);
                            }
                            continue;
                        }
                        let size = self.size_of_ty(fty);
                        if size <= 0 {
                            return false;
                        }
                        self.lvalue_from = "decl-memory";
                        if !self.value_addr(item) {
                            return false;
                        }
                        self.copy_mem(("rbp", dst as i64), ("rax", 0), size);
                    }
                }
                k += 1;
                continue;
            }
            if fty.pointers == 0 && fty.array.is_some() {
                // A field that is an array of scalars: `A s={7,{f(1),f(2),f(3)}};` fills it
                // element by element, the way a local array is filled.
                let mut inner = fty.clone();
                let count = inner.array.unwrap_or(0);
                inner.array = None;
                let iw = self.size_of_ty(&inner).max(1) as i32;
                let class_element = self.is_class_ty(&inner);
                if count == 0
                    || (!class_element
                        && (!matches!(iw, 1 | 4 | 8) || self.memory_class(&inner).is_some()))
                {
                    return false;
                }
                // A string is bytes into a one-byte array: `T a={f(5),"Name1"};`, which is
                // how the corpus writes a name field next to a value that is not constant.
                if let Expr::Str(text) = &list[k] {
                    if iw != 1 {
                        return false;
                    }
                    let bytes = text.as_bytes();
                    if bytes.len() > count {
                        return false;
                    }
                    for (j, b) in bytes.iter().enumerate() {
                        let _ = writeln!(
                            self.out,
                            "  mov byte ptr [rbp{}], {}",
                            dst + j as i32,
                            b
                        );
                    }
                    if bytes.len() < count {
                        let _ = writeln!(
                            self.out,
                            "  mov byte ptr [rbp{}], 0",
                            dst + bytes.len() as i32
                        );
                    }
                    k += 1;
                    continue;
                }
                // An array of classes takes one shape per element, the same way the local
                // array does: a class value, or a brace list of its fields.
                if self.is_class_ty(&inner) {
                    // The elements come from a brace list of their own, or straight out of
                    // the enclosing list when the braces are elided: `H h={9,{mk(1),mk(2)}};`
                    // and `H h={9,mk(1),mk(2)};` are the same initialiser.
                    let (items, braced) = match &list[k] {
                        Expr::Init(items) => (items.clone(), true),
                        _ => (list[k..].to_vec(), false),
                    };
                    if items.len() > count {
                        return false;
                    }
                    let size = self.size_of_ty(&inner);
                    if size <= 0 {
                        return false;
                    }
                    for (j, value) in items.iter().enumerate() {
                        let at = dst + j as i32 * iw;
                        match value {
                            Expr::Init(inner_list) => {
                                if !self.store_fields(&inner, inner_list, at) {
                                    return false;
                                }
                            }
                            item => {
                                let is_value = self
                                    .expr_type(item)
                                    .map(|t| self.is_class_ty(&t))
                                    .unwrap_or(false);
                                if !is_value {
                                    return false;
                                }
                                self.lvalue_from = "decl-memory";
                                if !self.value_addr(item) {
                                    return false;
                                }
                                self.copy_mem(("rbp", at as i64), ("rax", 0), size);
                            }
                        }
                    }
                    k += if braced { 1 } else { items.len() };
                    continue;
                }
                let Expr::Init(items) = &list[k] else {
                    return false;
                };
                if items.len() > count {
                    return false;
                }
                for (j, value) in items.iter().enumerate() {
                    self.expr(value);
                    self.store_width(dst + j as i32 * iw, iw);
                }
                k += 1;
                continue;
            }
            let fw = self.size_of_ty(fty).max(1) as i32;
            if !matches!(fw, 1 | 4 | 8) {
                return false;
            }
            self.expr(&list[k]);
            k += 1;
            self.store_width(dst, fw);
        }
        k == list.len()
    }

    /// A local brace initialiser whose values are not constants: `I64 a[4]={f(1),f(2)};`,
    /// `P q={f(10),f(20)};`, `P g[2]={mk(1),mk(4)};`. C runs these, so each value is
    /// evaluated in source order and stored into the frame slot the declaration already
    /// owns - the same thing the comma form `I64 a[3]=1,2,3;` does. A shape this does not
    /// write answers false, and the caller keeps its refusal: a guess here would be a
    /// silently wrong value, which is the one outcome worth refusing.
    fn runtime_init(&mut self, ty: &Type, init: &Expr, off: i32) -> bool {
        let list = match init {
            Expr::Init(list) => list,
            _ => return false,
        };
        if list.is_empty() {
            return false;
        }
        let mut element = ty.clone();
        element.array = None;
        let count = ty.array.unwrap_or(1);
        if count == 0 {
            return false;
        }
        let width = self.size_of_ty(&element).max(1) as i32;
        let whole = self.size_of_ty(ty);
        if whole <= 0 {
            return false;
        }
        self.zero_slot(off, whole);
        let is_class = self.is_class_ty(&element);
        if !is_class {
            if !matches!(width, 1 | 4 | 8) || self.memory_class(&element).is_some() {
                return false;
            }
            if list.len() > count {
                return false;
            }
            for (i, item) in list.iter().enumerate() {
                self.expr(item);
                self.store_width(off + i as i32 * width, width);
            }
            return true;
        }
        let size = width as i64;
        // One class, not an array of them: the list is its fields, and a field that is a
        // class takes a brace list or a class value of its own.
        if ty.array.is_none() {
            return self.store_fields(&element, list, off);
        }
        let layout = match self.fields_of(&element.base).cloned() {
            Some(layout) => layout,
            None => return false,
        };
        let field_widths: Vec<i32> = layout
            .iter()
            .map(|(_, _, fty)| self.size_of_ty(fty).max(1) as i32)
            .collect();
        // Each element is its own shape: a class value, a brace list, or scalars filling
        // its fields in order. `P g[2]={mk(1),{f(4),f(5)}};` mixes the first two.
        let mut k = 0;
        for e in 0..count {
            let at = off + e as i32 * width;
            if k >= list.len() {
                return true;
            }
            match &list[k] {
                Expr::Init(inner) => {
                    if !self.store_fields(&element, inner, at) {
                        return false;
                    }
                    k += 1;
                }
                item if self.expr_type(item).map(|t| self.is_class_ty(&t)).unwrap_or(false) =>
                {
                    self.lvalue_from = "decl-memory";
                    if !self.value_addr(item) {
                        return false;
                    }
                    self.copy_mem(("rbp", at as i64), ("rax", 0), size);
                    k += 1;
                }
                _ => {
                    if field_widths.iter().any(|w| !matches!(w, 1 | 4 | 8)) {
                        return false;
                    }
                    for (j, (_, foff, _)) in layout.iter().enumerate() {
                        if k >= list.len() {
                            return true;
                        }
                        self.expr(&list[k]);
                        k += 1;
                        self.store_width(at + *foff as i32, field_widths[j]);
                    }
                }
            }
        }
        k == list.len()
    }

    /// Copy `size` bytes from one memory operand to another, a word at a time and
    /// then a byte tail, with rdx as the scratch register.
    fn copy_mem(&mut self, dst: (&str, i64), src: (&str, i64), size: i64) {
        let mut at = 0;
        while at + 8 <= size {
            let _ = writeln!(
                self.out,
                "  mov rdx, {}\n  mov {}, rdx",
                operand(src.0, src.1 + at),
                operand(dst.0, dst.1 + at)
            );
            at += 8;
        }
        while at < size {
            let _ = writeln!(
                self.out,
                "  mov dl, {}\n  mov {}, dl",
                operand(src.0, src.1 + at),
                operand(dst.0, dst.1 + at)
            );
            at += 1;
        }
    }

    /// The address of a class value: an lvalue's address, or the temporary a call
    /// that returns a class of more than sixteen bytes has already filled.
    fn value_addr(&mut self, expr: &Expr) -> bool {
        if is_addressable(expr) {
            return self.lvalue_addr(expr);
        }
        // A class of sixteen bytes or less comes back in two registers, so it has no
        // address of its own. `mk().x` still reads a field of it, and a field needs an
        // address: spill the words into a temporary this frame owns and take that. A
        // conditional that yields a class is the same value in the same two registers,
        // and it was refused outright: `v[0] = c ? a : b;` stopped with "this class
        // value needs a variable, a field, an element or a call that returns one".
        // An assignment is the same: `(q = mk(7,8)).x` leaves the assigned class in
        // rax:rdx, because a chain reads it, so a field of it needs the same spill.
        if matches!(
            expr,
            Expr::Call { .. } | Expr::Ternary { .. } | Expr::Assign { .. }
        ) {
            if let Some(ty) = self.expr_type(expr) {
                if ty.pointers == 0 && ty.array.is_none() {
                    if let Some(size) = self.class_size(&ty.base) {
                        if size > 0 && size <= 16 {
                            self.expr(expr);
                            let slot = self.mem_temp(size);
                            let _ = writeln!(self.out, "  mov [rbp{}], rax", slot);
                            if size > 8 {
                                let _ = writeln!(self.out, "  mov [rbp{}], rdx", slot + 8);
                            }
                            let _ = writeln!(self.out, "  lea rax, [rbp{}]", slot);
                            return true;
                        }
                    }
                }
            }
        }
        if self
            .expr_type(expr)
            .and_then(|t| self.memory_class(&t))
            .is_some()
        {
            self.expr(expr);
            return true;
        }
        self.error(
            Span::default(),
            "this class value needs a variable, a field, an element or a call that returns one",
        );
        false
    }

    /// Is this expression a float value? `Some(true)` for a float, `Some(false)` for
    /// an integer, `None` when the type is not known: a value of unknown type must not
    /// be converted, because its bits may already be a double.
    fn value_is_float(&self, expr: &Expr) -> Option<bool> {
        match expr {
            Expr::Float(_) => Some(true),
            Expr::Int(_) | Expr::Char(_) | Expr::Bool(_) | Expr::Null => Some(false),
            _ => self
                .expr_type(expr)
                .map(|t| t.pointers == 0 && (t.base == "F64" || t.base == "F32")),
        }
    }

    /// Convert the value in rax when an assignment or an operation crosses the float
    /// boundary. A raw store put a double's bit pattern into an integer, so
    /// `I64 i=x;` kept 4.6e18 for 3.5 instead of 3.
    fn convert_value(&mut self, from: Option<bool>, to: Option<bool>) {
        match (from, to) {
            (Some(true), Some(false)) => {
                self.out
                    .push_str("  movq xmm0, rax\n  cvttsd2si rax, xmm0\n");
            }
            (Some(false), Some(true)) => {
                self.out
                    .push_str("  cvtsi2sd xmm0, rax\n  movq rax, xmm0\n");
            }
            _ => {}
        }
    }

    fn slot_sized(&mut self, name: &str, size: i64) -> i32 {
        if let Some((_, off)) = self.locals.iter().find(|(n, _)| n == name) {
            return *off;
        }
        let bytes = ((size.max(8) + 7) / 8) * 8;
        self.next_slot += bytes as i32;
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
    /// Compile a program that stands alone.
    pub fn compile(self, program: &Program) -> (String, Vec<CodegenError>) {
        self.compile_with(program, &Program::default())
    }

    /// Compile a program in the context of the rest of its tree: the classes,
    /// globals and signatures of `prelude` are known, and `program`'s own
    /// definitions win. This is what a HolyC file expects, because TempleOS
    /// compiles one namespace and most files include nothing.
    pub fn compile_with(
        mut self,
        program: &Program,
        prelude: &Program,
    ) -> (String, Vec<CodegenError>) {
        if !prelude.items.is_empty() {
            self.lay_out_classes(prelude);
            for item in &prelude.items {
                match item {
                    Item::Decl(d) => {
                        self.prelude_globals.insert(d.name.clone(), d.ty.clone());
                    }
                    Item::Function(f) => {
                        self.prelude_returns.insert(f.name.clone(), f.ret.clone());
                        if f.varargs {
                            self.vararg_fns.insert(f.name.clone());
                        }
                    }
                    _ => {}
                }
            }
        }
        self.functions = program
            .items
            .iter()
            .filter_map(|i| match i {
                Item::Function(f) if f.body.is_some() => Some(f.name.clone()),
                _ => None,
            })
            .collect();

        self.lay_out_classes(program);

        // A whole program is compiled from one AST, so the globals and the
        // signatures are known before the first function is emitted. Without them
        // `gr.dc2->body` has no type to read a field from.
        for item in &program.items {
            match item {
                Item::Decl(d) => {
                    self.globals
                        .entry(d.name.clone())
                        .or_default()
                        .push(GlobalDecl { ty: d.ty.clone(), file: d.file.clone() });
                }
                Item::Function(f) => {
                    self.returns.insert(f.name.clone(), f.ret.clone());
                    if f.varargs {
                        self.vararg_fns.insert(f.name.clone());
                    }
                }
                _ => {}
            }
        }
        // The function-pointer signatures travel with the program; the prelude's are
        // merged in so a pointer declared in a header can still be called.
        self.fn_sigs = program.fn_sigs.clone();
        self.fn_sigs.absorb(&prelude.fn_sigs);
        self.collect_prelude_signatures(prelude);
        self.collect_signatures(prelude);
        self.collect_signatures(program);
        self.collect_typedefs(prelude);
        self.collect_typedefs(program);
        self.collect_constants(prelude);
        self.collect_constants(program);
        self.collect_argpop(program);
        self.collect_argpop(prelude);
        self.emit(program)
    }

    /// Record the naked functions that end in `RET1 N`, which makes their callers put the
    /// arguments on the stack for the callee to drop. `N` has to be eight bytes for every
    /// parameter, or the return would take more or less off the caller's frame than the
    /// call put there, so a function that does not agree with itself is left out and its
    /// block refuses when it is compiled.
    fn collect_argpop(&mut self, program: &Program) {
        for item in &program.items {
            match item {
                Item::Function(f) => {
                    let Some(body) = &f.body else { continue };
                    let Some(n) = naked_ret1(body) else { continue };
                    let words = f.params.iter().filter(|p| !p.name.is_empty()).count() as i64;
                    if n != 8 * words {
                        continue;
                    }
                    self.argpop.insert(f.name.clone(), n);
                }
                // A top-level block's labels are the file's routines, and the count that
                // matters for each is what its `_extern` declaration says. The declaration
                // is an item of its own, so the signatures are already collected by the
                // time this runs.
                Item::Stmt(Stmt::Asm(tokens)) => {
                    for (name, n) in toplevel_argpop(tokens) {
                        let words = self
                            .signatures
                            .get(&name)
                            .map(|p| p.iter().filter(|p| !p.name.is_empty()).count())
                            .unwrap_or(0) as i64;
                        if words > 0 && n == 8 * words {
                            self.argpop.insert(name, n);
                        }
                    }
                }
                _ => {}
            }
        }
    }

    /// Record every function's parameters, so an omitted argument can take the
    /// default the declaration gives it.
    fn collect_signatures(&mut self, program: &Program) {
        for item in &program.items {
            if let Item::Function(f) = item {
                if let Some(existing) = self.signatures.get(&f.name) {
                    // Two files can declare the same name with different parameter
                    // lists. Filling an argument then pastes a default that may
                    // belong to the other declaration, so such a name is left
                    // exactly as its call wrote it.
                    if existing.len() != f.params.len() {
                        self.signature_conflict.insert(f.name.clone());
                    }
                }
                self.signatures.insert(f.name.clone(), f.params.clone());
                self.signature_alts
                    .entry(f.name.clone())
                    .or_default()
                    .push(f.params.clone());
            }
        }
    }

    /// The default a parameter takes, if any declaration of that name gives one
    /// this compilation can paste at a call site. The declaration this file sees
    /// comes first, then the prelude's copy - written where its macros were - and
    /// then every other declaration of the name, because a function is often
    /// declared once in a header that defines the macros its default uses and
    /// again in one that does not.
    fn default_for(&self, name: &str, index: usize) -> Option<Expr> {
        let usable = |value: &Option<Expr>| -> Option<Expr> {
            value.clone().filter(|v| self.default_usable(v))
        };
        if let Some(value) = self
            .signatures
            .get(name)
            .and_then(|p| p.get(index))
            .and_then(|p| usable(&p.default))
        {
            return Some(value);
        }
        if let Some(value) = self
            .prelude_signatures
            .get(name)
            .and_then(|p| p.get(index))
            .and_then(|p| usable(&p.default))
        {
            return Some(value);
        }
        for declaration in self.signature_alts.get(name)? {
            if let Some(value) = declaration.get(index).and_then(|p| usable(&p.default)) {
                return Some(value);
            }
        }
        None
    }

    fn collect_prelude_signatures(&mut self, program: &Program) {
        for item in &program.items {
            if let Item::Function(f) = item {
                self.prelude_signatures
                    .insert(f.name.clone(), f.params.clone());
            }
        }
    }

    /// Whether a default expression can be pasted at a call site as it stands: every
    /// name in it has to be something this compilation resolves there. A default that
    /// still names a macro from the file that wrote it cannot be used in another file
    /// - pasting it left `I64_MAX` and `pi` unresolved in 500 places.
    fn default_usable(&self, expr: &Expr) -> bool {
        match expr {
            Expr::Int(_)
            | Expr::Float(_)
            | Expr::Str(_)
            | Expr::Char(_)
            | Expr::Bool(_)
            | Expr::Null
            | Expr::Missing
            | Expr::DolDoc(_) => true,
            // An enum constant is a number this compilation knows.
            Expr::Ident(name) => self.constants.contains_key(name),
            Expr::Unary { expr, .. } => self.default_usable(expr),
            Expr::Binary { lhs, rhs, .. } => self.default_usable(lhs) && self.default_usable(rhs),
            Expr::Cast { expr, .. } => self.default_usable(expr),
            Expr::Ternary {
                cond,
                then,
                otherwise,
            } => {
                self.default_usable(cond)
                    && self.default_usable(then)
                    && self.default_usable(otherwise)
            }
            Expr::Call { callee, args } => {
                let known = matches!(&**callee, Expr::Ident(name) if name == "sizeof" || name == "offset");
                known && args.iter().all(|a| self.default_usable(a))
            }
            _ => false,
        }
    }

    /// Record what each `typedef` name stands for.
    fn collect_typedefs(&mut self, program: &Program) {
        for item in &program.items {
            if let Item::Typedef { name, ty, .. } = item {
                self.typedefs.insert(name.clone(), ty.clone());
            }
        }
    }

    /// The type behind a typedef name, following a chain of them. A typedef that
    /// adds pointers or dimensions keeps them: `typedef U8 *Str;` makes `Str` a
    /// `U8 *`, and `Str *p` a `U8 **`.
    fn resolved(&self, ty: &Type) -> Type {
        let mut out = ty.clone();
        for _ in 0..16 {
            let Some(alias) = self.typedefs.get(&out.base) else {
                return out;
            };
            let mut next = alias.clone();
            next.pointers += out.pointers;
            if next.array.is_none() {
                next.array = out.array;
                next.more = out.more.clone();
            }
            next.span = out.span;
            out = next;
        }
        out
    }

    /// Read the value of every enum constant in a program. A variant with no
    /// initialiser counts on from the one before it, as in C; an initialiser that
    /// this compiler cannot fold leaves the name unknown rather than guessing a
    /// number for it.
    fn collect_constants(&mut self, program: &Program) {
        let mut known: std::collections::HashMap<String, crate::consteval::Value> = self
            .constants
            .iter()
            .map(|(name, value)| {
                (
                    name.clone(),
                    crate::consteval::Value {
                        v: *value as f64,
                        integer: true,
                    },
                )
            })
            .collect();
        for item in &program.items {
            let Item::Enum(e) = item else { continue };
            let mut next = 0i64;
            for variant in &e.variants {
                let value = match &variant.value {
                    Some(expr) => match crate::consteval::eval(expr, &known) {
                        Some(folded) => folded.v as i64,
                        None => continue,
                    },
                    None => next,
                };
                next = value + 1;
                self.constants.insert(variant.name.clone(), value);
                known.insert(
                    variant.name.clone(),
                    crate::consteval::Value {
                        v: value as f64,
                        integer: true,
                    },
                );
            }
        }
    }

    /// Lay out every class in a program, parents first. A class that extends
    /// another needs its parent's size, and the file order does not always give
    /// that, so this goes in passes.
    /// The fields a class name has at this point in the program: the last definition
    /// written, which is what a single-namespace compilation does. When the use site
    /// can name its own file, this is where that choice will be made.
    fn fields_of(&self, name: &str) -> Option<&Vec<(String, i64, Type)>> {
        let variants = self.layouts.get(name)?;
        let chosen = self.pick_by_file(variants.iter().map(|l| (&l.file, &l.fields)))?;
        Some(chosen)
    }

    /// The definition that belongs to the file being compiled: its own first, then
    /// one from the same directory, then the last in the program. A tree defines the
    /// same class or global name in several files - `MyMass` is seven, `b` is a
    /// struct in one app and a `U8` in another - and each file means its own. The
    /// semantic pass applies the same rule, so the two cannot disagree about a field
    /// or a type.
    fn pick_by_file<'a, T>(&self, mut items: impl Iterator<Item = (&'a String, &'a T)>) -> Option<&'a T> {
        let mut variants: Vec<(&String, &T)> = items.by_ref().collect();
        let dir = |path: &str| match path.rfind('/') {
            Some(at) => path[..at].to_string(),
            None => String::new(),
        };
        let using = self.current_file.as_str();
        if !using.is_empty() {
            if let Some((_, found)) = variants.iter().rev().find(|(f, _)| f.as_str() == using) {
                return Some(*found);
            }
        }
        let here = dir(using);
        if !here.is_empty() {
            if let Some((_, found)) = variants.iter().rev().find(|(f, _)| dir(f) == here) {
                return Some(*found);
            }
        }
        variants.pop().map(|(_, found)| found)
    }

    /// Whether a file holds the globals every program sees. This is the checker's
    /// rule and the backend has to apply the same one: a program compiles inside the
    /// running system, so `Kernel/KGlbls.HC`'s `CTextGlbls text` is what `text` means
    /// in a file that declares nothing of its own, while `Demo/Games/Maze.HC`'s
    /// `U32 text[...]` is that file's own. The path may be relative, prefixed or
    /// absolute, so what says "kernel" is a path component named `Kernel`.
    fn is_shared_global(file: &str) -> bool {
        file.split(['/', '\\']).any(|part| part == "Kernel")
    }

    /// The type a global name has in the file being compiled. The order is the
    /// checker's: the file's own declaration, then the kernel's, then the nearest
    /// neighbour. Without the middle step the backend answered `U32 has no field
    /// font` for `text.font` in `Demo/Games/CharDemo.HC` - a refusal the checker had
    /// already stopped making, which is how one rule in two places drifts apart.
    fn global_type(&self, name: &str) -> Option<&Type> {
        let variants = self.globals.get(name)?;
        if variants.len() == 1 {
            return variants.first().map(|g| &g.ty);
        }
        let using = self.current_file.as_str();
        if let Some(found) = variants
            .iter()
            .rev()
            .find(|g| !using.is_empty() && g.file == using)
        {
            return Some(&found.ty);
        }
        if let Some(found) = variants
            .iter()
            .find(|g| !g.file.is_empty() && Self::is_shared_global(&g.file))
        {
            return Some(&found.ty);
        }
        self.pick_by_file(variants.iter().map(|g| (&g.file, &g.ty)))
    }

    fn lay_out_classes(&mut self, program: &Program) {
        let classes: Vec<(usize, &ClassDef)> = program
            .items
            .iter()
            .enumerate()
            .filter_map(|(index, i)| match i {
                Item::Class(c) => Some((index, c)),
                _ => None,
            })
            .collect();
        let mut pending: Vec<(usize, &ClassDef)> = classes;
        let mut guard = 0;
        while !pending.is_empty() && guard < 32 {
            guard += 1;
            let before = pending.len();
            let mut deferred: Vec<(usize, &ClassDef)> = Vec::new();
            for (index, class) in pending.drain(..) {
                let ready = match &class.parent {
                    Some(parent) => self.layouts.contains_key(parent),
                    None => true,
                };
                if ready {
                    self.layout(class, index);
                } else {
                    deferred.push((index, class));
                }
            }
            if deferred.len() == before {
                // A cycle, or a parent defined outside this program: lay the rest
                // out as they are rather than loop forever.
                for (index, class) in deferred {
                    self.layout(class, index);
                }
                break;
            }
            pending = deferred;
        }
    }

    /// Write the assembler for a program whose types are already known.
    fn emit(mut self, program: &Program) -> (String, Vec<CodegenError>) {
        let mut text = String::new();
        text.push_str(".intel_syntax noprefix\n.text\n");
        let toplevel: Vec<Stmt> = program
            .items
            .iter()
            .filter_map(|i| match i {
                // A top-level asm block is emitted at file scope, not inside the
                // function this backend makes of a file's top-level code.
                Item::Stmt(Stmt::Asm(_)) => None,
                Item::Stmt(s) => Some(s.clone()),
                _ => None,
            })
            .collect();
        let has_toplevel = !toplevel.is_empty();
        // The entry point, if the program has one: HolyC spells it `Main`, C spells it
        // `main`, and a file may have either. The call is only put there when there is
        // something to call: a `call __toplevel` with no such function is an undefined
        // symbol at link time.
        // A global whose initialiser is not data is assigned in `__toplevel` too, so
        // the function is needed when there is one of those as well.
        let wants_toplevel = has_toplevel
            || program
                .items
                .iter()
                .any(|i| matches!(i, Item::Decl(d) if d.init.is_some()));
        self.call_toplevel_in = if !wants_toplevel {
            None
        } else if program.items.iter().any(|i| matches!(i, Item::Function(f) if f.body.is_some() && f.name == "Main")) {
            Some("Main".to_string())
        } else if program.items.iter().any(|i| matches!(i, Item::Function(f) if f.body.is_some() && f.name == "main")) {
            Some("main".to_string())
        } else {
            None
        };
        for item in &program.items {
            match item {
                Item::Function(f) => {
                    if let Some(body) = &f.body {
                        let asm = self.function(f, body);
                        text.push_str(&asm);
                    }
                }
                // A top-level `asm { }` is the file's own code, not a statement of a
                // function this backend invents: the corpus writes a whole assembly-only
                // file that way, with each label a routine of its own. It is emitted where
                // it stands, with no frame of ours, and its labels are exported.
                Item::Stmt(Stmt::Asm(tokens)) => {
                    text.push_str(".text\n");
                    let outer = std::mem::replace(&mut self.out, String::new());
                    self.toplevel_asm = true;
                    self.naked = true;
                    self.asm_block(tokens);
                    self.naked = false;
                    self.toplevel_asm = false;
                    let body = std::mem::replace(&mut self.out, outer);
                    text.push_str(&body);
                }
                _ => {}
            }
        }
        // HolyC runs a file's top-level statements when the file is loaded, and this
        // backend used to drop them without a word: `I64 g=1; g=5; I64 main(){return g;}`
        // compiled and returned 1, and `Demo/Graphics/Blot.HC`, which is nothing but
        // top-level drawing calls, compiled to code that did nothing. They are emitted
        // as a function of their own, in the order the source wrote them, and the entry
        // point runs it before `Main`, which is the closest thing to "when the file is
        // loaded" that a standalone program has.
        // A C-ABI entry point so the output can be linked and run. HolyC's own
        // entry conventions come later; this is the smallest honest bridge.
        if self.functions.iter().any(|n| n == "Main") {
            text.push_str(
                ".globl main\nmain:\n  push rbp\n  mov rbp, rsp\n  call Main\n  pop rbp\n  ret\n",
            );
        }
        // Globals get real storage, or `gr.dc2->body` has an address but no object.
        if !self.globals.is_empty() {
            text.push_str(".data\n");
            let mut emitted: std::collections::HashSet<&str> = std::collections::HashSet::new();
            for item in &program.items {
                let Item::Decl(d) = item else { continue };
                if d.name.is_empty() || !emitted.insert(d.name.as_str()) {
                    continue;
                }
                // A global's initialiser is data, and every shape this emitter did
                // not recognise used to be written as zeros: `P g[3]={1,2,3,4,5,6}`
                // came out all zero and the program ran with the wrong numbers. The
                // values are folded here, and a shape that still cannot be written is
                // refused, because a zero where the source wrote a value is a silent
                // wrong answer.
                let (size, writes) = match &d.init {
                    None => (self.size_of_ty(&d.ty), Vec::new()),
                    Some(init) => match self.global_data(&d.ty, init) {
                        Ok((size, writes)) => (size, writes),
                        // `U8 *old_font=text.font;` is not data - it reads another
                        // global - and HolyC runs it when the file is loaded. The
                        // storage stays zeros here and the assignment goes into
                        // `__toplevel`, in declaration order, which is the same
                        // moment. A shape that cannot be written at all is still
                        // refused: that is a different answer from "not yet".
                        Err(why) if why == "a value that is not a constant" => {
                            self.runtime_inits.push(Stmt::Expr(Expr::Assign {
                                op: crate::ast::AssignOp::Assign,
                                lhs: Box::new(Expr::Ident(d.name.clone())),
                                rhs: Box::new(init.clone()),
                            }));
                            (self.size_of_ty(&d.ty), Vec::new())
                        }
                        Err(why) => {
                            self.errors.push(CodegenError {
                                message: format!(
                                    "the initialiser of the global `{}` is not data this backend can write: {}",
                                    d.name, why
                                ),
                                span: d.span,
                            });
                            (self.size_of_ty(&d.ty), Vec::new())
                        }
                    },
                };
                let _ = writeln!(text, ".globl {}", symbol(&d.name));
                let _ = writeln!(text, "{}:", symbol(&d.name));
                self.emit_global_bytes(&mut text, size, &writes);
            }
        }
        if wants_toplevel {
            // Back to code: the globals above left the assembler in `.data`, and a
            // function emitted there is data, which segfaults the moment it is called.
            text.push_str(".text\n");
            let f = Function {
                name: "__toplevel".to_string(),
                file: String::new(),
                ret: Type {
                    base: "U0".to_string(),
                    pointers: 0,
                    array: None,
                    more: Vec::new(),
                    span: Span::default(),
                },
                params: Vec::new(),
                varargs: false,
                // The file's own top-level statements are not a routine the language
                // calls through an interrupt, so they carry no number.
                interrupt_number: None,
                implicit_params: Vec::new(),
                body: Some(Stmt::Block({
                    let mut all = std::mem::take(&mut self.runtime_inits);
                    all.extend(toplevel.iter().cloned());
                    all
                })),
                span: Span::default(),
            };
            let body = f.body.clone().unwrap_or(Stmt::Block(Vec::new()));
            let asm = self.function(&f, &body);
            text.push_str(&asm);
        }
        if !self.strings.is_empty() {
            text.push_str(".section .rodata\n");
            for (i, value) in self.strings.iter().enumerate() {
                let _ = writeln!(text, ".Lstr{}:", i);
                for byte in value.as_bytes() {
                    let _ = writeln!(text, "  .byte {}", byte);
                }
                text.push_str("  .byte 0\n");
            }
        }
        text.push_str(".section .note.GNU-stack,\"\",@progbits\n");
        (text, self.errors)
    }

    /// The slots a value of this type fills from an initialiser list, in order: one
    /// per scalar, and one per scalar field of a class. A class inside a class
    /// recurses, because the list writes scalars, not whole fields.
    fn init_slots(&self, ty: &Type, offset: i64, out: &mut Vec<(i64, u8)>) {
        if out.len() > 65536 {
            return;
        }
        // One element, with the brackets taken off: an array of classes repeats the
        // class once per element.
        let mut bare = ty.clone();
        bare.array = None;
        bare.more = Vec::new();
        let is_class =
            bare.pointers == 0 && !is_builtin_name(&bare.base) && self.layouts.contains_key(&bare.base);
        let element = self.size_of_ty(&bare);
        let count = match ty.array {
            Some(n) => {
                let mut c = n.max(1) as i64;
                for d in &ty.more {
                    c *= (*d).max(1) as i64;
                }
                c
            }
            None => 1,
        };
        if is_class {
            let fields = self.fields_of(&bare.base).cloned().unwrap_or_default();
            for i in 0..count {
                let base = offset + i * element;
                for (_, off, fty) in &fields {
                    self.init_slots(fty, base + off, out);
                }
            }
        } else {
            let size = if bare.pointers > 0 { 8 } else { slot_width(element) };
            for i in 0..count {
                out.push((offset + i * element, size));
            }
        }
    }

    /// A global's initialiser as (offset, value, width) writes, with the size the
    /// object needs. The size can come from the initialiser itself, because
    /// `I64 a[]={1,2,3}` writes three words where the type says none.
    /// A `sizeof` in a global initialiser, folded to the number it is worth.
    ///
    /// `consteval` folds values, not types: it has no class layouts and no typedefs,
    /// so `I64 g = sizeof(I64);` was refused as "a value that is not a constant"
    /// while the same expression worked inside a function. The rewrite runs before
    /// the fold, so `sizeof(U8)+3` and a `sizeof` nested inside a bigger constant
    /// expression fold too.
    /// An integer in rax as a double in xmm0. `cvtsi2sd` reads a signed value, so a
    /// `U64` above 2^63 came out negative: `(F64)(U64)0xFFFFFFFFFFFFFFDE` answered
    /// -34.000000 where C answers 18446744073709551616.000000. The unsigned form
    /// halves the value, converts that, and doubles it back - the same sequence gcc
    /// emits.
    fn int_to_double(&mut self, unsigned64: bool) {
        if !unsigned64 {
            self.out.push_str("  cvtsi2sd xmm0, rax\n");
            return;
        }
        let n = self.label;
        self.label += 1;
        let _ = writeln!(self.out, "  test rax, rax\n  js .Lneg{}", n);
        self.out.push_str("  cvtsi2sd xmm0, rax\n");
        let _ = writeln!(self.out, "  jmp .Ldone{}", n);
        let _ = writeln!(self.out, ".Lneg{}:", n);
        self.out.push_str(
            "  mov rcx, rax\n  shr rcx, 1\n  and rax, 1\n  or rcx, rax\n  cvtsi2sd xmm0, rcx\n  addsd xmm0, xmm0\n",
        );
        let _ = writeln!(self.out, ".Ldone{}:", n);
    }

    /// An integer in rax as a double in `dest`: the unsigned way when the source is a
    /// `U64` whose top bit may be set. The argument-conversion path needs the same
    /// rule the cast does, or an argument is converted as if it were signed.
    fn int_to_double_in(&mut self, dest: &str, unsigned64: bool) {
        if !unsigned64 {
            let _ = writeln!(self.out, "  cvtsi2sd {}, rax", dest);
            return;
        }
        let n = self.label;
        self.label += 1;
        let _ = writeln!(self.out, "  test rax, rax\n  js .Lneg{}", n);
        let _ = writeln!(self.out, "  cvtsi2sd {}, rax", dest);
        let _ = writeln!(self.out, "  jmp .Ldone{}", n);
        let _ = writeln!(self.out, ".Lneg{}:", n);
        self.out
            .push_str("  mov rcx, rax\n  shr rcx, 1\n  and rax, 1\n  or rcx, rax\n");
        let _ = writeln!(self.out, "  cvtsi2sd {}, rcx\n  addsd {}, {}", dest, dest, dest);
        let _ = writeln!(self.out, ".Ldone{}:", n);
    }

    /// A `U64` needs the unsigned conversion; every narrower unsigned type fits in a
    /// signed 64-bit value, so `cvtsi2sd` is right for it.
    fn is_u64(ty: &Type) -> bool {
        ty.pointers == 0 && ty.array.is_none() && matches!(ty.base.as_str(), "U64" | "U0")
    }

    /// What a `sizeof` in a constant is worth: a pointer and an array by their whole
    /// size, a class by its layout, everything else by the width of its type. This is
    /// the same rule the function-level `sizeof` uses, kept in one place so a global
    /// initialiser cannot answer a different number than the same expression inside
    /// a function.
    fn size_value(&self, ty: &Type) -> i64 {
        if ty.pointers > 0 || ty.array.is_some() {
            self.size_of_ty(ty)
        } else {
            self.class_size(&ty.base).unwrap_or_else(|| self.size_of_ty(ty))
        }
    }

    fn fold_sizes(&self, expr: &Expr) -> Expr {
        match expr {
            Expr::SizeofType(ty) => Expr::Int(self.size_value(ty)),
            // `offset(CFAT32DirEntryLong.name1)` is a number the layout already
            // knows, and a global initialiser needs it as data:
            // `U8 fat_long_name_map[13]={offset(CFat32DirEntryLong.name1),...}` is how
            // the mirror writes its field table, and without this it was refused as
            // "a value that is not a constant".
            Expr::Call { callee, args }
                if matches!(&**callee, Expr::Ident(n) if n == "offset") && args.len() == 1 =>
            {
                if let Expr::Member { base, name, arrow } = &args[0] {
                    if !*arrow {
                        if let Expr::Ident(class) = &**base {
                            if let Some((off, _)) = self.field(class, name) {
                                return Expr::Int(off);
                            }
                        }
                    }
                }
                expr.clone()
            }
            Expr::SizeofExpr(inner) => match self.expr_type(inner) {
                Some(ty) => Expr::Int(self.size_value(&ty)),
                // `sizeof(CD3I32)` names a type rather than a value, and a class
                // name has no type of its own here; the layout does.
                None => match inner.as_ref() {
                    Expr::Ident(name) => match self.class_size(name) {
                        Some(size) => Expr::Int(size),
                        None => expr.clone(),
                    },
                    _ => expr.clone(),
                },
            },
            Expr::Unary { op, expr: inner } => Expr::Unary {
                op: *op,
                expr: Box::new(self.fold_sizes(inner)),
            },
            Expr::Binary { op, lhs, rhs } => Expr::Binary {
                op: *op,
                lhs: Box::new(self.fold_sizes(lhs)),
                rhs: Box::new(self.fold_sizes(rhs)),
            },
            Expr::Cast { ty, expr: inner } => Expr::Cast {
                ty: ty.clone(),
                expr: Box::new(self.fold_sizes(inner)),
            },
            Expr::Init(items) => {
                Expr::Init(items.iter().map(|i| self.fold_sizes(i)).collect())
            }
            other => other.clone(),
        }
    }

    fn global_data(&mut self, ty: &Type, init: &Expr) -> Result<(i64, Vec<(i64, SlotValue, u8)>), String> {
        let mut flat = Vec::new();
        flatten_init(init, &mut flat);
        let mut ty = ty.clone();
        if ty.array == Some(0) && !flat.is_empty() {
            ty.array = Some(match flat.as_slice() {
                // A string is as long as its text plus the terminator, not one value.
                [Expr::Str(text)] => text.as_bytes().len() + 1,
                _ => flat.len(),
            });
        }
        let mut slots = Vec::new();
        self.init_slots(&ty, 0, &mut slots);
        let size = self.size_of_ty(&ty);
        // A string is bytes, not a number: `U8 date[512] format "%s";` and
        // `U8 s[]="hi";` both write the text and its terminator.
        // Only an array of bytes holds the text itself. A `U8 *s="..."` global holds
        // the address of the text: writing the bytes into its eight-byte slot left
        // the pointer pointing at nothing, and a string longer than eight characters
        // was refused outright.
        if flat.len() == 1 && ty.pointers == 0 {
            if let Expr::Str(text) = &flat[0] {
                let bytes = text.as_bytes();
                // A C array of exactly the text's length has no room for the
                // terminator, and that is legal: `U8 char_map[26]="2223...9"` is how
                // `Demo/PhoneNumWords.HC` writes its table, and demanding the
                // terminator refused the file. The terminator is written only when
                // the object has room for it.
                if bytes.len() > size.max(1) as usize {
                    return Err("the text is longer than the object".to_string());
                }
                let mut writes = Vec::new();
                for (i, b) in bytes.iter().enumerate() {
                    writes.push((i as i64, SlotValue::Num(*b as i64), 1u8));
                }
                if (bytes.len() as i64) < size.max(1) {
                    writes.push((bytes.len() as i64, SlotValue::Num(0), 1u8));
                }
                return Ok((size.max(1), writes));
            }
        }
        // A row of a table can hold text and numbers: `class S{U8 n[4]; I64 k;};
        // S g[2]={{"ab",1},{"cd",2}};`. The values arrive flattened, so walk them a
        // row's worth of fields at a time: a string fills the byte array it lands in
        // and everything else is folded as a constant. The slot path cannot do this,
        // because a string is not a value it can fold.
        // The same row walk serves one class instance: `class N{U8 name[8]; I64 v;};
        // N gn={"abc",5};` is a row of one, and without this the string in it was
        // refused as a value that is not a constant.
        if ty.pointers == 0 && (ty.array.is_some() || self.layouts.contains_key(&ty.base)) && !flat.is_empty() {
            let elem = Type {
                array: None,
                ..ty.clone()
            };
            let row = self.size_of_ty(&elem);
            let fields = self.fields_of(&ty.base).cloned();
            if let Some(fields) = fields {
                if row > 0 && !fields.is_empty() && flat.len() % fields.len() == 0 {
                    let mut writes = Vec::new();
                    let mut ok = true;
                    for (idx, item) in flat.iter().enumerate() {
                        let base = (idx / fields.len()) as i64 * row;
                        let (_, off, fty) = &fields[idx % fields.len()];
                        let off = *off;
                        match item {
                            Expr::Str(text)
                                if fty.pointers == 0
                                    && matches!(fty.base.as_str(), "U8" | "I8")
                                    && fty.array.is_some() =>
                            {
                                let room = self.size_of_ty(fty);
                                let bytes = text.as_bytes();
                                if bytes.len() + 1 > room as usize {
                                    ok = false;
                                    break;
                                }
                                for (i, b) in bytes.iter().enumerate() {
                                    writes.push((
                                        base + off + i as i64,
                                        SlotValue::Num(*b as i64),
                                        1u8,
                                    ));
                                }
                                writes.push((
                                    base + off + bytes.len() as i64,
                                    SlotValue::Num(0),
                                    1u8,
                                ));
                            }
                            other => {
                                let folded = match crate::consteval::eval(
                                    other,
                                    &std::collections::HashMap::new(),
                                ) {
                                    Some(f) => f,
                                    None => {
                                        ok = false;
                                        break;
                                    }
                                };
                                let width = self.size_of_ty(fty).clamp(1, 8) as u8;
                                let bits = if !folded.integer && width == 8 {
                                    folded.v.to_bits() as i64
                                } else {
                                    folded.v as i64
                                };
                                writes.push((base + off, SlotValue::Num(bits), width));
                            }
                        }
                    }
                    if ok {
                        return Ok((size, writes));
                    }
                }
            }
        }
        // `U8 names[2][8]={"one","two"};` is a table of rows, and each string starts a
        // row: folding a string as a value refused the whole initialiser, so a table of
        // text could not be written at all.
        if ty.pointers == 0
            && ty.array.is_some()
            && !ty.more.is_empty()
            && matches!(ty.base.as_str(), "U8" | "I8")
            && !flat.is_empty()
            && flat.iter().all(|v| matches!(v, Expr::Str(_)))
        {
            let mut row = 1i64;
            for d in &ty.more {
                row *= (*d).max(1) as i64;
            }
            let mut writes = Vec::new();
            for (k, value) in flat.iter().enumerate() {
                let Expr::Str(text) = value else { continue };
                let bytes = text.as_bytes();
                if bytes.len() + 1 > row as usize {
                    return Err("a row of text is longer than the row".to_string());
                }
                let base = k as i64 * row;
                for (i, b) in bytes.iter().enumerate() {
                    writes.push((base + i as i64, SlotValue::Num(*b as i64), 1u8));
                }
                writes.push((base + bytes.len() as i64, SlotValue::Num(0), 1u8));
            }
            return Ok((size, writes));
        }
        // `class S{U8 n[4];}; S g[2]={{"ab"},{"cd"}};` is the same table one class
        // wide: each row is a class whose first field is the text.
        if ty.pointers == 0 && ty.array.is_some() && ty.more.is_empty() {
            let row = self.size_of_ty(&Type {
                array: None,
                ..ty.clone()
            });
            let first_text = self.fields_of(&ty.base).and_then(|fields| {
                fields.first().and_then(|(_, off, fty)| {
                    if *off == 0
                        && fty.pointers == 0
                        && matches!(fty.base.as_str(), "U8" | "I8")
                    {
                        Some(self.size_of_ty(fty))
                    } else {
                        None
                    }
                })
            });
            let strings: Option<Vec<&String>> = flat
                .iter()
                .map(|v| match v {
                    Expr::Str(text) => Some(text),
                    Expr::Init(items) => match items.as_slice() {
                        [Expr::Str(text)] => Some(text),
                        _ => None,
                    },
                    _ => None,
                })
                .collect();
            if let (Some(width), Some(strings)) = (first_text, strings) {
                if !strings.is_empty() && row > 0 {
                    let mut writes = Vec::new();
                    let mut ok = true;
                    for (k, text) in strings.iter().enumerate() {
                        let bytes = text.as_bytes();
                        if bytes.len() + 1 > width as usize {
                            ok = false;
                            break;
                        }
                        let base = k as i64 * row;
                        for (i, b) in bytes.iter().enumerate() {
                            writes.push((base + i as i64, SlotValue::Num(*b as i64), 1u8));
                        }
                        writes.push((base + bytes.len() as i64, SlotValue::Num(0), 1u8));
                    }
                    if ok {
                        return Ok((size, writes));
                    }
                }
            }
        }
        if flat.len() > slots.len() {
            return Err(format!(
                "{} values for {} slots",
                flat.len(),
                slots.len()
            ));
        }
        let mut writes = Vec::new();
        for (value, (offset, width)) in flat.iter().zip(slots.iter()) {
            // A pointer slot can hold an address: a string literal, `&global`, or the
            // name of a function. Writing a number there is not an option, and writing
            // zero is the silent wrong answer this whole path exists to avoid.
            if *width == 8 {
                let address = match value {
                    Expr::Str(text) => Some(SlotValue::Label(format!(
                        ".Lstr{}",
                        self.intern(text)
                    ))),
                    // `$IB,"<NOT>",BI=1$` is DolDoc text, and in a pointer slot it is
                    // the address of that text, exactly as a string literal is. It is
                    // how the mirror writes its icon tables: `U8 *imgs[N]={NULL,
                    // $IB,"<NOT>",BI=1$,...}` left twelve files without assembly.
                    Expr::DolDoc(text) => Some(SlotValue::Label(format!(
                        ".Lstr{}",
                        self.intern(text)
                    ))),
                    // `"a" "b"` written as one value is one string, and its address is
                    // the address of the joined text.
                    Expr::Concat(parts)
                        if !parts.is_empty()
                            && parts
                                .iter()
                                .all(|p| matches!(p, Expr::Str(_) | Expr::DolDoc(_))) =>
                    {
                        let mut joined = String::new();
                        for part in parts {
                            match part {
                                Expr::Str(t) | Expr::DolDoc(t) => joined.push_str(t),
                                _ => {}
                            }
                        }
                        Some(SlotValue::Label(format!(".Lstr{}", self.intern(&joined))))
                    }
                    Expr::Unary { op: UnOp::AddrOf, expr } => match expr.as_ref() {
                        Expr::Ident(name) if self.is_global(name) => {
                            Some(SlotValue::Label(symbol(name)))
                        }
                        // `&Fn` is the address of code, and an address is what the slot
                        // wants: `I64 vect[4]={&IntMy40,&IntMy41,...}` is how
                        // `Demo/Lectures/PCIInterrupts.HC` builds its interrupt vector
                        // table. Refusing it sent the whole initialiser to
                        // `__toplevel`, where an initialiser list cannot be written.
                        Expr::Ident(name) if self.functions.iter().any(|f| f == name) => {
                            Some(SlotValue::Label(symbol(name)))
                        }
                        _ => None,
                    },
                    Expr::Ident(name) if self.functions.iter().any(|f| f == name) => {
                        Some(SlotValue::Label(symbol(name)))
                    }
                    // `CMathODE *ode=NULL;` is the null pointer, and zero is exactly
                    // the value the slot wants: refusing it left thirteen files in the
                    // mirror without assembly over a global that holds nothing.
                    Expr::Null => Some(SlotValue::Num(0)),
                    _ => None,
                };
                if let Some(address) = address {
                    writes.push((*offset, address, *width));
                    continue;
                }
            }
            let folded = crate::consteval::eval(&self.fold_sizes(value), &std::collections::HashMap::new())
                .ok_or_else(|| "a value that is not a constant".to_string())?;
            if !folded.integer && *width < 8 {
                return Err("a float in an integer slot".to_string());
            }
            // A float is stored by its bits; an integer of the same width is its
            // value. Writing 1.0 as the number 1 would be a wrong answer nobody
            // would look for.
            let bits = if *width == 8 && !folded.integer {
                folded.v.to_bits() as i64
            } else {
                folded.v as i64
            };
            writes.push((*offset, SlotValue::Num(bits), *width));
        }
        Ok((size, writes))
    }

    /// Write the writes out, filling the gaps between them with zeros. A write that
    /// starts before the one before it ended is skipped: the list is in source order
    /// and an overlap is the initialiser's problem, not a reason to emit twice.
    fn emit_global_bytes(&self, text: &mut String, size: i64, writes: &[(i64, SlotValue, u8)]) {
        let mut sorted: Vec<(i64, SlotValue, u8)> = writes.to_vec();
        sorted.sort_by_key(|w| w.0);
        let mut at: i64 = 0;
        for (offset, value, width) in sorted {
            if offset < at {
                continue;
            }
            if offset > at {
                let _ = writeln!(text, "  .zero {}", offset - at);
                at = offset;
            }
            match (width, &value) {
                (8, SlotValue::Label(label)) => {
                    let _ = writeln!(text, "  .quad {}", label);
                }
                (8, SlotValue::Num(value)) => {
                    let _ = writeln!(text, "  .quad {}", value);
                }
                (4, SlotValue::Num(value)) => {
                    let _ = writeln!(text, "  .long {}", value);
                }
                (2, SlotValue::Num(value)) => {
                    let _ = writeln!(text, "  .word {}", value);
                }
                (_, SlotValue::Num(value)) => {
                    let _ = writeln!(text, "  .byte {}", value);
                }
                (_, SlotValue::Label(_)) => {
                    // A label in a slot narrower than a word is not an address.
                    let _ = writeln!(text, "  .byte 0");
                }
            }
            at += width as i64;
        }
        if size > at {
            let _ = writeln!(text, "  .zero {}", size - at);
        }
        if size < 1 {
            let _ = writeln!(text, "  .zero 1");
        }
    }

    /// Lay out a class the way the platform does: each field aligned to its own size,
    /// the whole rounded up to the largest alignment. A field whose size is unknown is
    /// laid out as a word and the class is marked unresolvable, because a wrong offset
    /// is a silent miscompile.
    fn layout(&mut self, class: &ClassDef, index: usize) {
        // `class MyMass:CMass` starts at the end of its parent, so the inherited
        // fields keep their offsets.
        let mut fields = Vec::new();
        let mut offset: i64 = 0;
        let mut align: i64 = 1;
        if let Some(parent) = &class.parent {
            if let Some(inherited) = self.fields_of(parent).cloned() {
                offset = self.sizes.get(parent).copied().unwrap_or(0);
                align = 8;
                fields = inherited;
            }
        }
        // In a union every field starts at the same place, and the union is as big
        // as its largest member. Laying a union out like a class would put every
        // field but the first at the wrong offset, which is silent wrong code.
        let base = offset;
        let mut widest = 0i64;
        // Fields that came from an anonymous union all sit at one offset.
        let mut group_base: Option<i64> = None;
        let mut group_end = 0usize;
        let mut group_widest = 0i64;
        for (index, field) in class.fields.iter().enumerate() {
            let in_group = class
                .union_groups
                .iter()
                .find(|(start, end)| index >= *start && index < *end)
                .copied();
            if let Some((start, end)) = in_group {
                if index == start {
                    offset = ((offset + 7) / 8) * 8;
                    group_base = Some(offset);
                    group_end = end;
                    group_widest = 0;
                }
            }
            let size = self.size_of_ty(&field.ty);
            let a = size.clamp(1, 8);
            if let Some(gb) = group_base {
                fields.push((field.name.clone(), gb, field.ty.clone()));
                group_widest = group_widest.max(size);
                if index + 1 == group_end {
                    offset = gb + group_widest;
                    group_base = None;
                }
            } else if class.is_union {
                fields.push((field.name.clone(), base, field.ty.clone()));
                widest = widest.max(size);
            } else {
                offset = ((offset + a - 1) / a) * a;
                fields.push((field.name.clone(), offset, field.ty.clone()));
                offset += size;
            }
            align = align.max(a);
        }
        if class.is_union {
            offset = base + widest;
        }
        let total = ((offset + align - 1) / align) * align;
        if !class.name.is_empty() {
            if std::env::var("HOLYC_DEBUG_LAYOUT").is_ok() {
                eprintln!(
                    "layout {} fields={} size={} in {}",
                    class.name,
                    fields.len(),
                    total,
                    self.current
                );
                if std::env::var("HOLYC_DEBUG_LAYOUT_FIELDS").is_ok() {
                    for f in fields.iter() {
                        eprintln!("  field {} off={} ty={:?}", f.0, f.1, f.2);
                    }
                }
            }
            self.sizes.insert(class.name.clone(), total);
            self.layouts
                .entry(class.name.clone())
                .or_default()
                .push(ClassLayout { fields, item: index, file: class.file.clone() });
            self.parents
                .insert(class.name.clone(), class.parent.clone());
        }
    }

    fn class_size(&self, name: &str) -> Option<i64> {
        if let Some(alias) = self.typedefs.get(name) {
            if alias.pointers == 0 && alias.array.is_none() && alias.base != name {
                return self.class_size(&alias.base);
            }
        }
        // A built-in type name is a type, never a class. TempleOS's own KernelA.HH
        // declares `I64i union I64` and `I32i union I32`, so the class table really
        // does hold an "I64" of several hundred bytes; letting it answer for the
        // built-in type made every I64 local a 512-byte slot and made `x = y` look
        // like a class copy.
        if is_builtin_name(name) {
            return None;
        }
        self.sizes.get(name).copied()
    }

    fn field(&self, class: &str, field: &str) -> Option<(i64, Type)> {
        // A typedef name is the class it names: with `typedef P P2;` a `P2 v` has
        // the fields of `P`, and reading the alias as an unknown class refused the
        // member.
        let start = match self.typedefs.get(class) {
            Some(alias) if alias.pointers == 0 && alias.array.is_none() => alias.base.clone(),
            _ => class.to_string(),
        };
        let mut current = Some(start);
        let mut depth = 0;
        while let Some(name) = current {
            if let Some(found) = self
                .fields_of(&name)?
                .iter()
                .find(|(n, _, _)| n == field)
                .map(|(_, off, ty)| (*off, ty.clone()))
            {
                return Some(found);
            }
            depth += 1;
            if depth > 16 {
                break;
            }
            current = self.parents.get(&name).cloned().flatten();
        }
        None
    }

    /// What type an expression has, when this subset can tell. Used to resolve
    /// `p->field` and `a[i]`, never to guess: `None` means the backend refuses.
    /// How the C ABI splits a class into eightbytes: a word whose fields are all
    /// floats goes in a vector register, a word with anything else in it goes in
    /// an integer one. `class CS{I64 a; F64 b;}` is one of each, and the class is
    /// passed as an integer register plus an xmm register rather than two integer
    /// ones.
    fn class_sse_words(&self, ty: &Type) -> Option<Vec<bool>> {
        if ty.pointers > 0 || ty.array.is_some() {
            return None;
        }
        let fields = self.fields_of(&ty.base)?.clone();
        let size = self.size_of_ty(ty);
        if size <= 0 {
            return None;
        }
        let words = (size as usize + 7) / 8;
        let mut sse = vec![true; words];
        for (_, off, fty) in fields.iter() {
            let start = (*off as usize) / 8;
            if start >= words {
                continue;
            }
            let fsize = self.size_of_ty(fty).max(1) as usize;
            let end = (((*off as usize) + fsize + 7) / 8).min(words);
            if let Some(sub) = self.class_sse_words(fty) {
                for (k, w) in (start..end).enumerate() {
                    if let Some(&bit) = sub.get(k) {
                        if !bit {
                            sse[w] = false;
                        }
                    }
                }
                continue;
            }
            let is_float = fty.pointers == 0 && (fty.base == "F64" || fty.base == "F32");
            if !is_float {
                for w in start..end.max(start + 1).min(words) {
                    sse[w] = false;
                }
            }
        }
        Some(sse)
    }

    /// A float scalar is the C ABI's second register file: it is passed and
    /// returned in xmm0..xmm7, not in an integer register. `F32` counts too, even
    /// though this backend carries it as a double, because the slot C gives it is
    /// a vector one all the same.
    fn is_sse_scalar(&self, ty: &Type) -> bool {
        ty.pointers == 0
            && ty.array.is_none()
            && (ty.base == "F64" || ty.base == "F32")
    }

    /// `F32` is carried as a double inside this backend, but the C ABI gives it a
    /// real four-byte float in a vector register. So it is narrowed on the way
    /// out of a call and widened on the way back in, at every boundary.
    fn is_f32(ty: &Type) -> bool {
        ty.pointers == 0 && ty.array.is_none() && ty.base == "F32"
    }

    /// A parameter that is a floating scalar, whatever the argument is.
    fn ty_is_float(ty: &Type) -> bool {
        ty.pointers == 0 && ty.array.is_none() && (ty.base == "F64" || ty.base == "F32")
    }

    /// A parameter that is an integer scalar.
    fn is_int_scalar(ty: &Type) -> bool {
        ty.pointers == 0
            && ty.array.is_none()
            && matches!(
                ty.base.as_str(),
                "I0" | "I8" | "I16" | "I32" | "I64" | "U0" | "U8" | "U16" | "U32" | "U64" | "Bool"
            )
    }

    /// The type a call's argument has to become: the callee's parameter type when
    /// every declaration of the name agrees about it, and nothing when they do not.
    /// A name declared twice with different types gets no conversion, because
    /// guessing which declaration the callee was compiled from is worse than
    /// passing the bits as they are.
    fn param_type(&self, name: &str, index: usize) -> Option<Type> {
        let chosen = self
            .signatures
            .get(name)
            .or_else(|| self.prelude_signatures.get(name))
            .and_then(|p| p.get(index))?
            .ty
            .clone();
        for params in self.signature_alts.get(name).into_iter().flatten() {
            if let Some(p) = params.get(index) {
                if Self::ty_is_float(&p.ty) != Self::ty_is_float(&chosen)
                    || Self::is_int_scalar(&p.ty) != Self::is_int_scalar(&chosen)
                {
                    return None;
                }
            }
        }
        Some(chosen)
    }

    fn expr_type(&self, expr: &Expr) -> Option<Type> {
        match expr {
            Expr::Ident(name) => self
                .types
                .get(name)
                .or_else(|| self.global_type(name))
                .or_else(|| self.prelude_globals.get(name))
                .cloned()
                // TempleOS keeps the current task and CPU behind segment bases:
                // the FS base points at the CTask and the GS base at the CCPU.
                .or_else(|| segment_builtin(name)),
            Expr::Member { base, name, arrow } => {
                // `CDirEntry.start` names a field of a class, not a value: HolyC
                // uses it as the field's offset, and `offset(CDirEntry.start)` is
                // the same number written as a call.
                if let Expr::Ident(class) = &**base {
                    if !*arrow && self.layouts.contains_key(class) {
                        return Some(Type::named("I64", Span::default()));
                    }
                }
                let t = self.expr_type(base)?;
                let base_type = if *arrow {
                    if t.pointers == 0 {
                        return None;
                    }
                    Type {
                        pointers: t.pointers - 1,
                        array: None,
                        ..t
                    }
                } else {
                    t
                };
                if base_type.pointers > 0 {
                    return None;
                }
                match self.field(&base_type.base, name) {
                    Some((_, ty)) => Some(ty),
                    None => {
                        if std::env::var("HOLYC_DEBUG_MEMBERS").is_ok() {
                            eprintln!(
                                "field miss: class={} field={} base={:?}",
                                base_type.base, name, base
                            );
                        }
                        None
                    }
                }
            }
            Expr::Index { base, .. } => {
                let t = self.expr_type(base)?;
                // An array of pointers keeps its pointer level when indexed:
                // `CMeshEdVertex *t[3]` has elements of type `CMeshEdVertex *`, not
                // of type `CMeshEdVertex`. Dropping it made `t[0]->field` fail.
                // One index drops one dimension: `Panel *panels[Y][X]` indexed twice
                // is a `Panel *`, and reading it as `Panel` made `panels[y][x]`
                // look like a whole class.
                if t.array.is_some() {
                    let mut rest = t.more.clone();
                    let next = if rest.is_empty() {
                        None
                    } else {
                        Some(rest.remove(0))
                    };
                    return Some(Type {
                        array: next,
                        more: rest,
                        ..t
                    });
                }
                if t.pointers > 0 {
                    let mut pointee = Type {
                        pointers: t.pointers - 1,
                        array: None,
                        ..t.clone()
                    };
                    // Indexing a pointer whose pointee is a row gives that row:
                    // `m[i]` on `I64 m[2][3]` is an `I64[3]`, and reading it as one
                    // integer made `m[i][j]` step a whole row for `j`.
                    if pointee.pointers == 0 && !pointee.more.is_empty() {
                        pointee.array = Some(pointee.more.remove(0));
                    }
                    Some(pointee)
                } else {
                    Some(Type {
                        pointers: 0,
                        array: None,
                        ..t
                    })
                }
            }
            Expr::Cast { ty, .. } => Some(ty.clone()),
            // `&x` is a pointer to x's type, `*p` is what p points at, and the
            // rest of the unary operators keep the operand's type.
            Expr::Unary { op, expr } => {
                let inner = self.expr_type(expr)?;
                match op {
                    UnOp::AddrOf => {
                        // `&t` on an array is a pointer to the whole array, so the
                        // row's dimensions travel with the pointer: `I64 (*p)[2]` and
                        // `p=&t` are the same type, and the step of `p+1` is the row.
                        let mut ty = Type {
                            pointers: inner.pointers + 1,
                            array: None,
                            ..inner.clone()
                        };
                        if inner.pointers == 0 {
                            if let Some(n) = inner.array {
                                let mut dims = vec![n];
                                dims.extend(inner.more.iter().copied());
                                ty.more = dims;
                            }
                        }
                        Some(ty)
                    }
                    UnOp::Deref => {
                        if inner.pointers == 0 {
                            None
                        } else {
                            let mut pointee = Type {
                                pointers: inner.pointers - 1,
                                array: None,
                                ..inner.clone()
                            };
                            // A pointer to a row of four is dereferenced to that row:
                            // `*(a+1)` is an `I64[4]`, and the row's address is the
                            // value. Reading it as one integer loaded the row's first
                            // element.
                            if pointee.pointers == 0 && !pointee.more.is_empty() {
                                pointee.array = Some(pointee.more.remove(0));
                            }
                            Some(pointee)
                        }
                    }
                    UnOp::Not => Some(Type::named("Bool", Span::default())),
                    _ => Some(inner),
                }
            }
            // `a = b` has the type of its target, and `a ? b : c` the type of b.
            Expr::Assign { lhs, .. } => self.expr_type(lhs),
            // A conditional's type is the one both branches can be read as: a float
            // branch makes the whole thing a float, and the integer branch is
            // converted. Reading only the first branch's type sent `c ? 1 : 2.5` to
            // the caller as an integer, and the double's bits came out as
            // 4612811918334230528.000000.
            Expr::Ternary {
                then, otherwise, ..
            } => match self.expr_type(then) {
                Some(t) if t.pointers == 0 && matches!(t.base.as_str(), "F64" | "F32") => Some(t),
                other => match self.expr_type(otherwise) {
                    Some(t) if t.pointers == 0 && matches!(t.base.as_str(), "F64" | "F32") => {
                        Some(t)
                    }
                    _ => other,
                },
            },
            Expr::Comma(list) => list.last().and_then(|e| self.expr_type(e)),
            // `*p++` is a dereference of the value the increment produced, and that
            // value has the operand's type: without this the pointee width was
            // unknown, so a `U8 *` was read eight bytes at a time and the loop walked
            // past the end of the string.
            Expr::Postfix { expr, .. } => self.expr_type(expr),
            Expr::Bool(_) => Some(Type::named("Bool", Span::default())),
            Expr::Call { callee, .. } => match &**callee {
                Expr::Ident(name) => self
                    .returns
                    .get(name)
                    .or_else(|| self.prelude_returns.get(name))
                    .cloned()
                    // A call through a variable is a call through a function pointer,
                    // and the declaration `Big (*f)(I64)` gives the return type as the
                    // pointer's target. Without it a class the call returned had no
                    // type, and `t[1]=f(7)` was refused as "a class of 24 bytes cannot
                    // be assigned from a single value".
                    // A call through a variable is a call through a function
                    // pointer, and the declaration `Big (*f)(I64)` gives the return
                    // type as the pointer's target. That used to be read only when
                    // the target was a class, so `F64 (*p)(F64)` had no type at all:
                    // the result was placed in an integer register and a `%f` print
                    // of it read whatever happened to be left in xmm0.
                    .or_else(|| {
                        let t = self.expr_type(&Expr::Ident(name.clone()))?;
                        if t.pointers == 1 && t.array.is_none() {
                            Some(Type {
                                pointers: 0,
                                ..t
                            })
                        } else {
                            None
                        }
                    }),
                // A call through anything else is a call through a function pointer
                // too: `f.fp(q).x` reads a field of the result of a call made through
                // a field, and the callee's type is the pointer whose target is the
                // return type. Without this the field had no type to read and the
                // statement was refused as a member access it could not resolve.
                other => {
                    let t = self.expr_type(other)?;
                    // `(*fp)(x)`: the deref already left the function's return type,
                    // so it is not stripped again - `CDocEntry *(*fp)(CDoc *)` returns
                    // a pointer, and reading it as the class itself made
                    // `doc=(*fp_doc_put)(Fs)` a class assignment of a smaller target.
                    if matches!(other, Expr::Unary { op: UnOp::Deref, .. }) {
                        Some(t)
                    } else if t.pointers == 1 && t.array.is_none() {
                        Some(Type {
                            pointers: 0,
                            ..t
                        })
                    } else {
                        None
                    }
                }
            },
            Expr::Binary { op, lhs, rhs } => match op {
                BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge | BinOp::Eq | BinOp::Ne => {
                    Some(Type {
                        base: "Bool".to_string(),
                        pointers: 0,
                        array: None,
                        more: Vec::new(),
                        span: Span::default(),
                    })
                }
                // Otherwise the wider of the two sides decides, and a float wins:
                // `v*10.0` is a float because one side is.
                _ => {
                    let l = self.expr_type(lhs);
                    let r = self.expr_type(rhs);
                    // `q-p` on two pointers is a count of elements, not an address.
                    // Keeping the pointer type here made the next constant scale that
                    // count again: `(q-p)+2` came out 19 where 5 was right.
                    let is_pointer = |t: &Option<Type>| {
                        t.as_ref()
                            .map(|t| t.pointers > 0 || t.array.is_some())
                            .unwrap_or(false)
                    };
                    if *op == BinOp::Sub && is_pointer(&l) && is_pointer(&r) {
                        return Some(Type {
                            base: "I64".to_string(),
                            pointers: 0,
                            array: None,
                            more: Vec::new(),
                            span: Span::default(),
                        });
                    }
                    // `t+1` on an array of classes is a pointer to an element, not the
                    // array itself: keeping the array type made `(t+1)->v` fail with
                    // "-> needs a pointer" and made a sum of two pointers keep a shape
                    // it no longer has.
                    if matches!(op, BinOp::Add | BinOp::Sub) {
                        let side = if is_pointer(&l) { l.clone() } else { r.clone() };
                        if let Some(mut t) = side {
                            if t.pointers > 0 || t.array.is_some() {
                                // The step is the whole element, and for a
                                // two-dimensional array the element is a row:
                                // `I64 a[3][4]` plus one is a pointer to four
                                // integers. Dropping the row here made `*(a+1)` load
                                // the first integer instead of being the row's
                                // address, so `*(*(a+1)+2)` read a number as a
                                // pointer and the program died on it.
                                t.array = None;
                                t.pointers = t.pointers.max(1);
                                return Some(t);
                            }
                        }
                    }
                    let is_float = |t: &Option<Type>| {
                        t.as_ref()
                            .map(|t| t.base == "F64" || t.base == "F32")
                            .unwrap_or(false)
                    };
                    if is_float(&l) || is_float(&r) {
                        Some(Type {
                            base: "F64".to_string(),
                            pointers: 0,
                            array: None,
                            more: Vec::new(),
                            span: Span::default(),
                        })
                    } else {
                        // The usual arithmetic conversions: an operand of a narrower
                        // type converts to the wider one, a type narrower than an
                        // `int` is promoted to a signed `int` first, and at the same
                        // width an unsigned operand makes the result unsigned.
                        // Taking the left operand's type instead made `U32 u; I64 b;
                        // u-b` a 32-bit subtraction that wrapped: 100-200 answered
                        // 4294967196 where C answers -100, and a differential run
                        // against gcc found it.
                        match (&l, &r) {
                            (Some(a), Some(b)) => {
                                let rank = |t: &Type| -> (i64, bool) {
                                    let size = self.size_of_ty(t);
                                    if size < 4 {
                                        return (4, false);
                                    }
                                    let unsigned =
                                        matches!(t.base.as_str(), "U32" | "U64");
                                    (size, unsigned)
                                };
                                let (ls, lu) = rank(a);
                                let (rs, ru) = rank(b);
                                let (size, unsigned) = if ls > rs {
                                    (ls, lu)
                                } else if rs > ls {
                                    (rs, ru)
                                } else {
                                    (ls, lu || ru)
                                };
                                let base = match (size, unsigned) {
                                    (4, false) => "I32",
                                    (4, true) => "U32",
                                    (8, false) => "I64",
                                    (8, true) => "U64",
                                    (_, false) => "I64",
                                    (_, true) => "U64",
                                };
                                Some(Type {
                                    base: base.to_string(),
                                    pointers: 0,
                                    array: None,
                                    more: Vec::new(),
                                    span: Span::default(),
                                })
                            }
                            _ => l.or(r),
                        }
                    }
                }
            },
            Expr::Int(_) | Expr::Char(_) => Some(Type {
                base: "I64".to_string(),
                pointers: 0,
                array: None,
                more: Vec::new(),
                span: Span::default(),
            }),
            Expr::Float(_) => Some(Type {
                base: "F64".to_string(),
                pointers: 0,
                array: None,
                more: Vec::new(),
                span: Span::default(),
            }),
            Expr::Str(_) => Some(Type {
                base: "U8".to_string(),
                pointers: 1,
                array: None,
                more: Vec::new(),
                span: Span::default(),
            }),
            _ => None,
        }
    }

    /// Emit the address of an lvalue into rax. Returns false when the expression is
    /// not something this backend can address.
    fn lvalue_addr(&mut self, expr: &Expr) -> bool {
        let _ = &self.lvalue_from;
        match expr {
            Expr::Ident(name) => {
                if let Some(off) = self.local(name) {
                    let _ = writeln!(self.out, "  lea rax, [rbp{}]", off);
                    return true;
                }
                // A global declared in another file of the tree is still reached
                // through rip; its storage belongs to that file's unit, so a link
                // of the whole program finds it.
                if self.global_type(name).is_some() || self.prelude_globals.contains_key(name) {
                    let _ = writeln!(self.out, "  lea rax, [rip+{}]", symbol(name));
                    return true;
                }
                if segment_register(name).is_some() {
                    // The value is the address, so a store through it needs no `lea`.
                    self.expr(expr);
                    return true;
                }
                self.error(Span::default(), format!("unknown name {}", name));
                false
            }
            Expr::Member { base, name, arrow } => {
                let Some(base_type) = self.expr_type(base) else {
                    if std::env::var("HOLYC_DEBUG_MEMBERS").is_ok() {
                        eprintln!("member miss in {}: base={:?} field={}", self.current, base, name);
                    }
                    self.error(
                        Span::default(),
                        "this member access needs a type the backend cannot resolve yet",
                    );
                    return false;
                };
                if *arrow {
                    if base_type.pointers == 0 {
                        if std::env::var("HOLYC_DEBUG_MEMBERS").is_ok() {
                            eprintln!(
                                "arrow miss: base={:?} type={} field={}",
                                base, base_type.base, name
                            );
                        }
                        self.error(Span::default(), "-> needs a pointer");
                        return false;
                    }
                    // The pointer's value is the base address.
                    self.expr(base);
                } else {
                    if base_type.pointers > 0 {
                        self.error(Span::default(), ". needs a value, not a pointer");
                        return false;
                    }
                    // `Make(2).a` reads a field of a class a call returned. The value
                    // has an address because the callee filled a temporary the caller
                    // owns, so the base is evaluated rather than addressed.
                    self.lvalue_from = "member-base";
                    if !self.value_addr(base) {
                        return false;
                    }
                }
                let class = base_type.base.clone();
                let Some((off, _)) = self.field(&class, name) else {
                    self.error(Span::default(), format!("{} has no field {}", class, name));
                    return false;
                };
                if off != 0 {
                    let _ = writeln!(self.out, "  add rax, {}", off);
                }
                true
            }
            Expr::Index { base, index } => {
                let Some(base_type) = self.expr_type(base) else {
                    if std::env::var("HOLYC_DEBUG_MEMBERS").is_ok() {
                        eprintln!("index miss: base={:?}", base);
                    }
                    self.error(
                        Span::default(),
                        "this index needs a type the backend cannot resolve yet",
                    );
                    return false;
                };
                let mut rest = base_type.more.clone();
                let next = if rest.is_empty() {
                    None
                } else {
                    Some(rest.remove(0))
                };
                // Dropping an array dimension keeps the pointer count, because the
                // element of `U8 *names[3]` is a pointer: stepping one byte instead of
                // eight made `names[1]` land inside `names[0]`. Indexing a pointer
                // itself dereferences one level.
                let elem = if base_type.array.is_some() {
                    Type {
                        array: next,
                        more: rest,
                        ..base_type.clone()
                    }
                } else if base_type.pointers > 0 && !base_type.more.is_empty() {
                    // A pointer whose pointee is a row: `m[i]` on the parameter
                    // `I64 m[2][3]` is the row itself, so the pointer level goes and
                    // the row's dimensions stay. Keeping the pointer made the step
                    // eight bytes a row, and a row of classes came out twenty-four
                    // bytes instead of forty-eight.
                    Type {
                        pointers: base_type.pointers - 1,
                        array: next,
                        more: rest,
                        ..base_type.clone()
                    }
                } else {
                    Type {
                        pointers: base_type.pointers.saturating_sub(1),
                        array: None,
                        more: Vec::new(),
                        ..base_type.clone()
                    }
                };
                // The element's size comes from the class table: `Big g[3]` steps
                // twenty-four bytes an element, and reading the built-in size gave
                // eight, so `g[1]` landed inside `g[0]` and every store through it
                // overwrote a neighbour.
                let size = self.size_of_ty(&elem);
                // An array base gives its element's address; a pointer base has to be
                // loaded first. Reading `grid[1][1]` on `P *grid[2][2]` loaded the
                // pointer in `grid[1][0]` and stepped from that, so the second index
                // walked off into nothing.
                if base_type.pointers > 0 && base_type.array.is_none() {
                    self.expr(base);
                } else if !self.lvalue_addr(base) {
                    return false;
                }
                self.out.push_str("  push rax\n");
                // The base address is on the stack while the index runs, and an index
                // can be a call: `arr[printf("xy\n") % 2].x` put the base on the stack,
                // then entered `printf` with rsp eight bytes off sixteen, and the
                // program died on an aligned move with nothing printed. The push is
                // counted now, so a call inside an index pads against it.
                self.stack_extra += 1;
                self.expr(index);
                let _ = writeln!(self.out, "  mov rcx, {}", size);
                self.out
                    .push_str("  imul rax, rcx\n  pop rcx\n  add rax, rcx\n");
                self.stack_extra -= 1;
                true
            }
            // `*ptr = x`: the value of the pointer is the address.
            Expr::Unary {
                op: UnOp::Deref,
                expr,
            } => {
                self.expr(expr);
                true
            }
            // `(CDate *)p = x` and `((U8 *)p)[i] = x` keep the lvalue inside.
            Expr::Cast { expr: inner, .. } => self.lvalue_addr(inner),
            _ => {
                // `Bt(&tmpg->type,&SPf_SEL)` where `#define SPf_SEL 7`, and
                // `LBtr(&doc_e->de_flags,&DOCEf_DFT_LEN)` where `DOCEf_DFT_LEN` is 60:
                // both ask for the address of a constant, and both look like slips in
                // TempleOS's own source - the statement right after the first one
                // passes `SPf_SEL` with no `&`. A temporary's address is not what was
                // meant, so say what is wrong instead of guessing.
                if matches!(expr, Expr::Int(_) | Expr::Float(_) | Expr::Char(_)) {
                    if std::env::var("HOLYC_DEBUG_ASSIGN").is_ok() {
                        eprintln!("constant address in {}: {:?}", self.current, expr);
                    }
                    self.error(Span::default(), "the address of a constant is not an address");
                    return false;
                }
                if std::env::var("HOLYC_DEBUG_ASSIGN").is_ok() {
                    eprintln!("assign miss in {} from {}: {:?}", self.current, self.lvalue_from, expr);
                }
                self.error(Span::default(), "this expression is not assignable yet");
                false
            }
        }
    }

    fn function(&mut self, f: &Function, body: &Stmt) -> String {
        // A naked function: the body is one asm block and that block builds its own frame.
        // The corpus writes its assembly-only routines that way - `PUSH RBP; MOV RBP,RSP;
        // ...; POP RBP; RET1 32` - and a prologue of ours in front of that would leave the
        // stack eight bytes off, so the block's own `RET1 32` would return into the frame
        // pointer it just popped. Nothing is written here but the label and the block.
        let sole_asm = match body {
            Stmt::Asm(tokens) => Some(tokens.as_slice()),
            Stmt::Block(stmts) if stmts.len() == 1 => match &stmts[0] {
                Stmt::Asm(tokens) => Some(tokens.as_slice()),
                _ => None,
            },
            _ => None,
        };
        if let Some(tokens) = sole_asm {
            if asm_builds_frame(tokens) {
                self.locals.clear();
                self.types.clear();
                self.next_slot = 0;
                self.user_labels.clear();
                self.pending_labels.clear();
                self.current = f.name.clone();
                self.current_file = f.file.clone();
                let outer = std::mem::take(&mut self.out);
                self.naked = true;
                self.asm_block(tokens);
                self.naked = false;
                let body_text = std::mem::replace(&mut self.out, outer);
                let mut text = String::new();
                let _ = writeln!(text, ".globl {}", symbol(&f.name));
                let _ = writeln!(text, "{}:", symbol(&f.name));
                text.push_str(&body_text);
                return text;
            }
        }
        self.locals.clear();
        // Types are per function too. Keeping them across functions meant a local
        // named `c` typed F64 in one function gave the same name that type in the
        // next one, and `c[0].p` then asked an F64 for a field.
        self.types.clear();
        self.next_slot = 0;
        self.user_labels.clear();
        self.pending_labels.clear();
        self.current = f.name.clone();
        self.current_file = f.file.clone();
        self.breaks.clear();
        self.continues.clear();
        self.hidden_ret = None;
        self.mem_temps = 0;

        let outer = std::mem::take(&mut self.out);
        const ARG_REGS: [&str; 6] = ["rdi", "rsi", "rdx", "rcx", "r8", "r9"];
        // A class passed by value is not one register. Two words of it go in two
        // registers, which is what the C ABI does for a class of sixteen bytes or
        // less, and the callee has to write both into the local slot. Before this the
        // caller handed over the first word of the class and the callee read the second
        // half of it out of the saved frame pointer: `Sum(q)` returned 180 for 42.
        // A class of more than sixteen bytes comes in on the stack, and a function
        // that returns one is handed a pointer to write the result through, in rdi,
        // which shifts every other argument one register along.
        let ret_mem = self
            .returns
            .get(&f.name)
            .cloned()
            .and_then(|t| self.memory_class(&t));
        let mut reg = 0usize;
        if ret_mem.is_some() {
            let off = self.slot_sized("$memret", 8);
            let _ = writeln!(self.out, "  mov [rbp{}], rdi", off);
            self.hidden_ret = Some(off);
            reg = 1;
        }
        // Where the next argument that lives on the stack sits: [rbp+16] is the
        // return address and the saved frame pointer.
        let mut stack_at = 16i64;
        let mut spilled = false;
        let mut sse = 0usize;
        let mut spilled_sse = false;
        // A `...` function's body reads `argc` and `argv` without declaring them, so
        // the two implicit parameters are bound here, after the declared ones, in the
        // same registers and stack slots the caller uses for them.
        for param in f.params.iter().chain(f.implicit_params.iter()) {
            if let Some(size) = self.memory_class(&param.ty) {
                let bytes = (size + 7) / 8 * 8;
                if !param.name.is_empty() {
                    self.types.insert(param.name.clone(), param.ty.clone());
                    let off = self.slot_sized(&param.name, bytes);
                    self.copy_mem(("rbp", off as i64), ("rbp", stack_at), size);
                }
                stack_at += bytes;
                continue;
            }
            // A float arrives in xmm0..xmm7, never in an integer register, and
            // integer arguments that ran out of integer registers do not push it
            // onto the stack: the two register files are counted apart.
            if self.is_sse_scalar(&param.ty) {
                if param.name.is_empty() {
                    if !spilled_sse && sse < 8 {
                        sse += 1;
                    } else {
                        spilled_sse = true;
                        stack_at += 8;
                    }
                    continue;
                }
                self.types.insert(param.name.clone(), param.ty.clone());
                let off = self.slot_sized(&param.name, 8);
                // C hands an `F32` over as a four-byte float; it is widened here
                // once and stays wide inside this backend.
                let narrow = Self::is_f32(&param.ty);
                if !spilled_sse && sse < 8 {
                    if narrow {
                        let _ = writeln!(
                            self.out,
                            "  cvtss2sd xmm{}, xmm{}\n  movq [rbp{}], xmm{}",
                            sse, sse, off, sse
                        );
                    } else {
                        let _ = writeln!(self.out, "  movq [rbp{}], xmm{}", off, sse);
                    }
                    sse += 1;
                } else {
                    spilled_sse = true;
                    if narrow {
                        let _ = writeln!(
                            self.out,
                            "  movss xmm15, [rbp+{}]\n  cvtss2sd xmm15, xmm15\n  movq [rbp{}], xmm15",
                            stack_at, off
                        );
                    } else {
                        let _ = writeln!(self.out, "  mov rax, [rbp+{}]", stack_at);
                        let _ = writeln!(self.out, "  mov [rbp{}], rax", off);
                    }
                    stack_at += 8;
                }
                continue;
            }
            let words = self.param_words(&param.ty);
            if param.name.is_empty() {
                if spilled || reg + words > ARG_REGS.len() {
                    spilled = true;
                    stack_at += 8 * words as i64;
                } else {
                    reg += words;
                }
                continue;
            }
            self.types.insert(param.name.clone(), param.ty.clone());
            let off = self.slot_sized(&param.name, 8 * words as i64);
            // A class of two words takes one register from each file when one of
            // its eightbytes is all floats: `class CS{I64 a; F64 b;}` arrives as
            // an integer register and an xmm register, the way C passes it.
            let sse_words = self.class_sse_words(&param.ty);
            let want_sse = sse_words
                .as_ref()
                .map(|v| v.iter().filter(|b| **b).count())
                .unwrap_or(0);
            let want_int = words - want_sse;
            let int_ok = want_int == 0 || (!spilled && reg + want_int <= ARG_REGS.len());
            let sse_ok = want_sse == 0 || (!spilled_sse && sse + want_sse <= 8);
            if int_ok && sse_ok {
                let mut ir = reg;
                let mut sr = sse;
                for w in 0..words {
                    let is_sse = sse_words
                        .as_ref()
                        .map(|v| v.get(w).copied().unwrap_or(false))
                        .unwrap_or(false);
                    if is_sse {
                        let _ = writeln!(self.out, "  movq [rbp{}], xmm{}", off + 8 * w as i32, sr);
                        sr += 1;
                    } else {
                        let _ = writeln!(
                            self.out,
                            "  mov [rbp{}], {}",
                            off + 8 * w as i32,
                            ARG_REGS[ir]
                        );
                        ir += 1;
                    }
                }
                reg = ir;
                sse = sr;
            } else {
                // The seventh register's worth of arguments onward sits above the
                // saved frame pointer: return address, saved rbp. A class of two
                // words takes two of those slots, and reading only the first lost
                // its second field (`Sum8(...,q)` returned 31 for 41).
                if !int_ok {
                    spilled = true;
                }
                if !sse_ok {
                    spilled_sse = true;
                }
                for w in 0..words {
                    let _ = writeln!(self.out, "  mov rax, [rbp+{}]", stack_at + 8 * w as i64);
                    let _ = writeln!(self.out, "  mov [rbp{}], rax", off + 8 * w as i32);
                }
                stack_at += 8 * words as i64;
            }
        }
        self.stmt(body);
        let frame = ((self.next_slot + 15) / 16) * 16;
        let body_text = std::mem::replace(&mut self.out, outer);

        let mut text = String::new();
        let _ = writeln!(text, ".globl {}", symbol(&f.name));
        let _ = writeln!(text, "{}:", symbol(&f.name));
        text.push_str("  push rbp\n  mov rbp, rsp\n");
        if frame > 0 {
            let _ = writeln!(text, "  sub rsp, {}", frame);
        }
        if self.call_toplevel_in.as_deref() == Some(f.name.as_str()) {
            text.push_str("  call __toplevel\n");
            self.call_toplevel_in = None;
        }
        text.push_str(&body_text);
        // The label goes first: an explicit `return` jumps here, so anything
        // emitted before it would be skipped on every `return` and only the
        // falling-off-the-end path would hand the value over. That went unnoticed
        // while the move was a plain copy of bits that were already in place; it
        // stopped being invisible when an `F32` return had to convert.
        let _ = writeln!(text, ".Lret_{}:", f.name);
        if self.is_sse_scalar(&f.ret) {
            // The C ABI returns a double in xmm0, and a caller compiled by gcc
            // reads it there. The body leaves the bits in rax. An `F32` goes back
            // as a four-byte float, so the double is narrowed first.
            if Self::is_f32(&f.ret) {
                text.push_str("  movq xmm0, rax\n  cvtsd2ss xmm0, xmm0\n");
            } else {
                text.push_str("  movq xmm0, rax\n");
            }
        } else if let Some(sw) = self.class_sse_words(&f.ret) {
            if sw.len() == 2 {
                match (sw[0], sw[1]) {
                    (false, true) => text.push_str("  movq xmm0, rdx\n"),
                    (true, false) => text.push_str("  movq xmm0, rax\n  movq rax, rdx\n"),
                    (true, true) => text.push_str("  movq xmm0, rax\n  movq xmm1, rdx\n"),
                    _ => {}
                }
            }
        }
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
            // HolyC lets an assembly instruction stand on its own as a statement:
            // `PUSHFD` / `CLI` / `POPFD` around a critical section, with no `asm`
            // block and no semicolon. These are the ones that need no operand.
            Stmt::Expr(Expr::Ident(name)) if crate::token::bare_instruction(name).is_some() => {
                let instruction = crate::token::bare_instruction(name).unwrap_or(name);
                let _ = writeln!(self.out, "  {}", instruction);
            }
            // `_extern "Name";` names a symbol the rest of the image provides. It is a
            // declaration and nothing runs, so its whole meaning is that the name is
            // not this file's; the parser hands it over as the concatenation of
            // `_extern` and the name, which the backend would otherwise refuse as text
            // it cannot build. HolyC writes it at file scope and inside `asm` blocks.
            Stmt::Expr(Expr::Concat(parts))
                if matches!(parts.first(), Some(Expr::Ident(n)) if n == "_extern") => {}
            Stmt::Expr(e) => {
                if let Ok(f) = std::env::var("HOLYC_DEBUG_ASSIGN_FN") {
                    if f == self.current {
                        eprintln!("stmt {}: {:?}", self.current, e);
                    }
                }
                self.expr(e);
            }
            Stmt::Decl(d) => {
                // `U8 s[]="hi there";` is as long as its text. The unsized array got
                // one word of frame and the terminator went past it - to `[rbp0]`,
                // which the assembler read as a symbol the linker could not find.
                let mut ty = d.ty.clone();
                if ty.pointers == 0 && matches!(ty.array, None | Some(0)) {
                    if let Some(Expr::Str(text)) = &d.init {
                        ty.array = Some(text.as_bytes().len() + 1);
                    }
                    // `I64 a[]={f(1),f(2),f(3)};` is as long as its list. The frame slot was
                    // sized from an array of no length, so the stores ran past it.
                    if let Some(Expr::Init(list)) = &d.init {
                        if !list.is_empty() && ty.array == Some(0) {
                            // The list is one value per element when the element is not a
                            // class, or when every value is a class value or a brace list.
                            let element_is_class = self.is_class_ty(&ty);
                            let countable = !element_is_class
                                || list.iter().all(|item| {
                                    matches!(item, Expr::Init(_))
                                        || self
                                            .expr_type(item)
                                            .map(|t| self.is_class_ty(&t))
                                            .unwrap_or(false)
                                });
                            if countable {
                                ty.array = Some(list.len());
                            }
                        }
                    }
                }
                let size = self.size_of_ty(&ty);
                let off = self.slot_sized(&d.name, size);
                self.types.insert(d.name.clone(), ty.clone());
                let mut initialised = false;
                // `I64 a[3]=1,2,3;` initialises three elements. Read as one comma
                // expression it stored only the last value, in the first element, and
                // the other two stayed zero.
                if let Some(init) = &d.init {
                    if ty.array.is_some() {
                        if let Expr::Comma(list) = init {
                        let mut element = ty.clone();
                        element.array = None;
                        let width = self.size_of_ty(&element).max(1) as i32;
                        for (i, item) in list.iter().enumerate() {
                            self.expr(item);
                            let at = off + i as i32 * width;
                            match width {
                                1 => {
                                    let _ = writeln!(self.out, "  mov byte ptr [rbp{}], al", at);
                                }
                                4 => {
                                    let _ = writeln!(self.out, "  mov dword ptr [rbp{}], eax", at);
                                }
                                _ => {
                                    let _ = writeln!(self.out, "  mov [rbp{}], rax", at);
                                }
                            }
                        }
                        initialised = true;
                        }
                    }
                    // `P t[2]={1,2,3,4};`, `I64 a[3]={1,2,3};` and a class local started
                    // from braces are the brace form of the same thing, and they used to
                    // be refused. The values are the ones the global emitter folds,
                    // stored into the frame slot.
                    // A string into a `U8` array is bytes, not the address of the
                    // text: `U8 s[4]="abc";` used to store the pointer and leave the
                    // array uninitialised, so `s[2]` read a byte of the pointer.
                    let bytes = matches!(init, Expr::Init(_))
                        || (matches!(init, Expr::Str(_)) && ty.array.is_some());
                    if bytes {
                        match self.global_data(&ty, init) {
                            Ok((_, writes)) => {
                                for (at, value, width) in writes {
                                    let at = off + at as i32;
                                    match value {
                                        SlotValue::Num(v) => match width {
                                            8 => {
                                                // `mov qword ptr [mem], imm64` is not an
                                                // instruction: x86 takes at most a
                                                // sign-extended 32-bit immediate into
                                                // memory, so a wide value goes through a
                                                // register. A local float array
                                                // initialiser hit this and the assembler
                                                // refused the whole file.
                                                let _ = writeln!(
                                                    self.out,
                                                    "  movabs rax, {}
  mov [rbp{}], rax",
                                                    v, at
                                                );
                                            }
                                            4 => {
                                                let _ = writeln!(
                                                    self.out,
                                                    "  mov dword ptr [rbp{}], {}",
                                                    at, v
                                                );
                                            }
                                            2 => {
                                                let _ = writeln!(
                                                    self.out,
                                                    "  mov word ptr [rbp{}], {}",
                                                    at, v
                                                );
                                            }
                                            _ => {
                                                let _ = writeln!(
                                                    self.out,
                                                    "  mov byte ptr [rbp{}], {}",
                                                    at, v
                                                );
                                            }
                                        },
                                        SlotValue::Label(label) => {
                                            let _ = writeln!(
                                                self.out,
                                                "  lea rax, [rip+{}]\n  mov [rbp{}], rax",
                                                label, at
                                            );
                                        }
                                    }
                                }
                                initialised = true;
                            }
                            Err(why) => {
                                // `I64 a[4]={f(1),f(2)};` and `P q={f(10),f(20)};` are not data
                                // the backend can write as a table, because the values are not
                                // constants - but they are initialisers, and C runs them.
                                // `runtime_init` evaluates each value and stores it into the
                                // frame; it answers false for a shape it does not write, so
                                // anything else keeps the refusal below rather than a guess.
                                if !self.runtime_init(&ty, init, off) {
                                    self.error(
                                        Span::default(),
                                        format!(
                                            "this initialiser is not data the backend can write: {}",
                                            why
                                        ),
                                    );
                                    return;
                                }
                                initialised = true;
                            }
                        }
                    }
                }
                if !initialised {
                    if let Some(init) = &d.init {
                        if let Some(class_size) = self.memory_class(&ty) {
                            if self
                                .expr_type(init)
                                .and_then(|t| self.memory_class(&t))
                                .is_none()
                            {
                                self.error(
                                    Span::default(),
                                    "a class of more than sixteen bytes needs a class value to start from",
                                );
                                return;
                            }
                            self.lvalue_from = "decl-memory";
                            if !self.value_addr(init) {
                                return;
                            }
                            self.copy_mem(("rbp", off as i64), ("rax", 0), class_size);
                            initialised = true;
                        }
                    }
                }
                if !initialised {
                    if let Some(init) = &d.init {
                        // A class of nine to sixteen bytes comes back in rax:rdx, and
                        // this path stored only rax: `S t=Make(40)` left the second
                        // half of `t` at zero, so `t.v[1]` read 0 where 2 was right.
                        // A class value that already lives somewhere - `F g=f;` - has
                        // to have both words loaded from it; evaluating it as a value
                        // loads the first word alone and stored whatever rdx held, so
                        // `g`'s second half came out as zero or rubbish.
                        if self.param_words(&ty) == 2
                            && self.value_is_float(init) != Some(true)
                            && is_addressable(init)
                        {
                            if !self.value_addr(init) {
                                return;
                            }
                            let _ = writeln!(self.out, "  mov rdx, [rax+8]");
                            let _ = writeln!(self.out, "  mov rax, [rax]");
                            let _ = writeln!(self.out, "  mov [rbp{}], rax", off);
                            let _ = writeln!(self.out, "  mov [rbp{}], rdx", off + 8);
                        } else if self.param_words(&ty) == 2
                            && self.value_is_float(init) != Some(true)
                        {
                            self.expr(init);
                            let _ = writeln!(self.out, "  mov [rbp{}], rax", off);
                            let _ = writeln!(self.out, "  mov [rbp{}], rdx", off + 8);
                        } else {
                            self.expr(init);
                            let from = self.value_is_float(init);
                            let to = Some(
                                d.ty.pointers == 0
                                    && (d.ty.base == "F64" || d.ty.base == "F32"),
                            );
                            self.convert_value(from, to);
                            // Stored at the declared width, so the slot's upper bytes
                            // cannot keep an older value that a later load would read.
                            let size = self.size_of_ty(&ty);
                            match size {
                                1 => {
                                    let _ = writeln!(self.out, "  mov byte ptr [rbp{}], al", off);
                                }
                                2 => {
                                    let _ = writeln!(self.out, "  mov word ptr [rbp{}], ax", off);
                                }
                                4 => {
                                    let _ = writeln!(self.out, "  mov dword ptr [rbp{}], eax", off);
                                }
                                _ => {
                                    let _ = writeln!(self.out, "  mov [rbp{}], rax", off);
                                }
                            }
                        }
                    } else {
                        let _ = writeln!(self.out, "  mov qword ptr [rbp{}], 0", off);
                    }
                }
            }
            Stmt::Return(value) => {
                // A function that returns a class returns its words, not its address:
                // nine to sixteen bytes come back in rax:rdx, which is what the C ABI
                // does and what the caller's assignment now expects. Returning the
                // address left `q=Make(20,22)` with 20 in `q.a` and nothing in `q.b`.
                let ret = self.returns.get(&self.current).cloned();
                let words = ret.as_ref().map(|t| self.param_words(t)).unwrap_or(1);
                let ret_is_class = ret
                    .as_ref()
                    .filter(|t| t.pointers == 0)
                    .and_then(|t| self.class_size(&t.base))
                    .is_some();
                // Only a variable, a field or an element can be returned by its words.
                // Anything else is a value the expression already produced.
                let addressable = value.as_ref().map(is_addressable).unwrap_or(false);
                if let Some(off) = self.hidden_ret {
                    let size = ret.as_ref().and_then(|t| self.memory_class(t)).unwrap_or(0);
                    if let Some(v) = value {
                        // The value has to be the class the function promises. TempleOS
                        // declares `CDirEntry MGFind(...)` and returns a pointer, and
                        // copying that pointer's bytes out as if they were the class
                        // would be a silent wrong answer.
                        if let Some(ty) = self.expr_type(v) {
                            if self.memory_class(&ty) != Some(size) {
                                self.error(
                                    Span::default(),
                                    format!(
                                        "this function returns a class of {} bytes, but the value is a {}",
                                        size, ty.base
                                    ),
                                );
                                return;
                            }
                        }
                        self.lvalue_from = "return-memory";
                        if !self.value_addr(v) {
                            return;
                        }
                        let _ = writeln!(self.out, "  mov rcx, [rbp{}]", off);
                        self.copy_mem(("rcx", 0), ("rax", 0), size);
                    }
                    let _ = writeln!(self.out, "  mov rax, [rbp{}]", off);
                    let name = self.current.clone();
                    let _ = writeln!(self.out, "  jmp .Lret_{}", name);
                    return;
                }
                if let Some(v) = value {
                    if words == 2 && addressable {
                        self.lvalue_from = "return";
                        if self.lvalue_addr(v) {
                            self.out.push_str("  mov rdx, [rax+8]\n  mov rax, [rax]\n");
                        }
                    } else if words == 2 {
                        // A class of nine to sixteen bytes that is not a variable - a
                        // call's result or a conditional's - is already a value in
                        // rax:rdx, the same two words the caller reads. Returning the
                        // address of it, or refusing it, left `return c?a:b;` a
                        // construct the backend stopped on.
                        self.expr(v);
                    } else if ret_is_class && addressable {
                        self.lvalue_from = "return";
                        if self.lvalue_addr(v) {
                            self.out.push_str("  mov rax, [rax]\n");
                        }
                    } else {
                        self.expr(v);
                        // A float returned where the function promises an integer is
                        // converted, not reinterpreted: the raw bits of 1.5 came back
                        // as 0x3FF8000000000000 and the caller read 0. The other
                        // direction is the same rule.
                        let expr_is_float = self
                            .expr_type(v)
                            .map(|t| matches!(t.base.as_str(), "F64" | "F32"))
                            .unwrap_or(false);
                        let ret_is_float = ret
                            .as_ref()
                            .map(|t| matches!(t.base.as_str(), "F64" | "F32"))
                            .unwrap_or(false);
                        if expr_is_float && !ret_is_float {
                            self.out.push_str("  movq xmm0, rax\n  cvttsd2si rax, xmm0\n");
                        } else if !expr_is_float && ret_is_float {
                            self.out.push_str("  cvtsi2sd xmm0, rax\n  movq rax, xmm0\n");
                        }
                        // A narrow return type cuts the value to its own width:
                        // `U8 F() {return -1;}` left -1 in rax, so the caller compared
                        // -1 against 255 and answered no.
                        if let Some(ty) = ret.as_ref().filter(|t| t.pointers == 0) {
                            let size = self.size_of_ty(ty);
                            let unsigned = matches!(
                                ty.base.as_str(),
                                "U8" | "U16" | "U32" | "Bool"
                            );
                            match (size, unsigned) {
                                (1, true) => self.out.push_str("  movzx eax, al\n"),
                                (1, false) => self.out.push_str("  movsx rax, al\n"),
                                (2, true) => self.out.push_str("  movzx eax, ax\n"),
                                (2, false) => self.out.push_str("  movsx rax, ax\n"),
                                (4, true) => self.out.push_str("  mov eax, eax\n"),
                                (4, false) => self.out.push_str("  movsxd rax, eax\n"),
                                _ => {}
                            }
                        }
                    }
                } else {
                    self.out.push_str("  mov rax, 0\n");
                }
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
                let _ = writeln!(self.out, "  je .Lend{}", n);
                self.breaks.push(n);
                self.continues.push(format!(".Lwhile{}", n));
                self.stmt(body);
                self.continues.pop();
                self.breaks.pop();
                let _ = writeln!(self.out, "  jmp .Lwhile{}", n);
                let _ = writeln!(self.out, ".Lend{}:", n);
            }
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
                    let _ = writeln!(self.out, "  je .Lend{}", n);
                }
                self.breaks.push(n);
                self.continues.push(format!(".Lstep{}", n));
                self.stmt(body);
                self.continues.pop();
                self.breaks.pop();
                let _ = writeln!(self.out, ".Lstep{}:", n);
                if let Some(step) = step {
                    self.expr(step);
                }
                let _ = writeln!(self.out, "  jmp .Lfor{}", n);
                let _ = writeln!(self.out, ".Lend{}:", n);
            }
            Stmt::DoWhile { body, cond } => {
                let n = self.next_label();
                let _ = writeln!(self.out, ".Ldo{}:", n);
                self.breaks.push(n);
                self.continues.push(format!(".Lstep{}", n));
                self.stmt(body);
                self.continues.pop();
                self.breaks.pop();
                let _ = writeln!(self.out, ".Lstep{}:", n);
                self.expr(cond);
                self.out.push_str("  test rax, rax\n");
                let _ = writeln!(self.out, "  jne .Ldo{}", n);
                let _ = writeln!(self.out, ".Lend{}:", n);
            }
            Stmt::Switch { scrutinee, body } => {
                let end = self.next_label();
                let slot = self.slot_sized(&format!(".switch{}", end), 8);
                self.expr(scrutinee);
                let _ = writeln!(self.out, "  mov [rbp{}], rax", slot);

                let Stmt::Block(list) = &**body else {
                    self.error(self.span_of(stmt), "a switch body must be a block");
                    return;
                };
                let mut labels: Vec<usize> = Vec::new();
                let mut default_label: Option<usize> = None;
                for s in list {
                    match case_behind(s) {
                        Some(Stmt::Case(_))
                        | Some(Stmt::CaseAuto)
                        | Some(Stmt::CaseRange(_, _)) => labels.push(self.next_label()),
                        Some(Stmt::Default) => default_label = Some(self.next_label()),
                        _ => {}
                    }
                }
                let mut next = 0usize;
                // `case:` takes one more than the case before it, and zero when it is
                // the first arm. The value has to be a constant, or the compiler cannot
                // know what it is.
                let mut previous: Option<i64> = None;
                for s in list {
                    match case_behind(s) {
                        Some(Stmt::CaseAuto) => {
                            let label = labels[next];
                            next += 1;
                            let value = match previous {
                                Some(v) => v + 1,
                                None => 0,
                            };
                            previous = Some(value);
                            let _ = writeln!(self.out, "  mov rax, {}", value);
                            let _ = writeln!(self.out, "  mov rcx, [rbp{}]", slot);
                            self.out.push_str("  cmp rcx, rax\n");
                            let _ = writeln!(self.out, "  je .Lcase{}", label);
                        }
                        Some(Stmt::Case(value)) => {
                            let label = labels[next];
                            next += 1;
                            previous = constant_case_value(value);
                            self.expr(value);
                            let _ = writeln!(self.out, "  mov rcx, [rbp{}]", slot);
                            self.out.push_str("  cmp rcx, rax\n");
                            let _ = writeln!(self.out, "  je .Lcase{}", label);
                        }
                        // `case 1...5:` is one arm for a whole range. Subtracting
                        // the low end and comparing unsigned against the width tests
                        // both ends in two instructions.
                        Some(Stmt::CaseRange(low, high)) => {
                            let label = labels[next];
                            next += 1;
                            self.expr(low);
                            self.out.push_str("  push rax\n");
                            self.stack_extra += 1;
                            self.expr(high);
                            self.out.push_str("  mov r9, rax\n  pop r8\n");
                            self.stack_extra -= 1;
                            let _ = writeln!(self.out, "  mov rcx, [rbp{}]", slot);
                            self.out
                                .push_str("  mov rdx, rcx\n  sub rdx, r8\n  sub r9, r8\n");
                            self.out.push_str("  cmp rdx, r9\n");
                            let _ = writeln!(self.out, "  jbe .Lcase{}", label);
                        }
                        _ => {}
                    }
                }
                let _ = writeln!(
                    self.out,
                    "  jmp {}",
                    default_label
                        .map(|l| format!(".Lcase{}", l))
                        .unwrap_or_else(|| format!(".Lend{}", end))
                );

                // `break` inside an arm leaves the switch, so the switch is a
                // break target just like a loop.
                self.breaks.push(end);
                let mut next = 0usize;
                for s in list {
                    if let Stmt::Label(name, _) = s {
                        if case_behind(s).is_some() {
                            let id = self.define_label(name);
                            let _ = writeln!(self.out, ".Luser{}_{}:", id, name);
                        }
                    }
                    match case_behind(s) {
                        Some(Stmt::Case(_))
                        | Some(Stmt::CaseAuto)
                        | Some(Stmt::CaseRange(_, _)) => {
                            let _ = writeln!(self.out, ".Lcase{}:", labels[next]);
                            next += 1;
                        }
                        Some(Stmt::Default) => {
                            if let Some(l) = default_label {
                                let _ = writeln!(self.out, ".Lcase{}:", l);
                            }
                        }
                        _ => self.stmt(s),
                    }
                }
                self.breaks.pop();
                let _ = writeln!(self.out, ".Lend{}:", end);
            }
            Stmt::Goto(name) => {
                let id = self.goto_label(name);
                let _ = writeln!(self.out, "  jmp .Luser{}_{}", id, name);
            }
            Stmt::Label(name, inner) => {
                let id = self.define_label(name);
                let _ = writeln!(self.out, ".Luser{}_{}:", id, name);
                self.stmt(inner);
            }
            Stmt::Break => match self.breaks.last().copied() {
                Some(label) => {
                    let _ = writeln!(self.out, "  jmp .Lend{}", label);
                }
                None => self.error(self.span_of(stmt), "break outside a loop or switch"),
            },
            Stmt::Continue => match self.continues.last().cloned() {
                Some(label) => {
                    let _ = writeln!(self.out, "  jmp {}", label);
                }
                None => self.error(self.span_of(stmt), "continue outside a loop"),
            },
            // A `#define` or `#help_index` that sits inside a function body is a
            // compile-time line: it has already done its work, so it emits nothing.
            Stmt::Directive { .. } => {}
            Stmt::Empty => {}
            // `asm { MOV RAX,5; }` is stage one of the assembler: the plain instructions
            // the corpus writes inline, translated to the Intel syntax this backend
            // already emits. Anything outside the subset is refused by name - a wrong
            // instruction is worse than a refusal, and a block that clobbered rsp or rbp
            // would corrupt the frame this backend builds.
            Stmt::Asm(tokens) => self.asm_block(tokens),
            other => {
                self.error(
                    self.span_of(other),
                    format!("{} is not supported by the backend yet", kind_name(other)),
                );
            }
        }
    }

    /// One `asm { ... }` block, stage one. The instructions are emitted as written, in
    /// the Intel syntax the whole file already uses. The subset is deliberately small
    /// and every other shape is refused by name, because a silently wrong instruction
    /// is the one outcome worse than a refusal:
    ///   * MOV, ADD, SUB, XOR, AND, OR, CMP with two operands; PUSH, POP, INC, DEC, NEG,
    ///     NOT, CALL and JMP/Jcc with one; NOP and LEAVE with none;
    ///   * an operand may be a named register, an integer immediate, a symbol, `&name`
    ///     for a symbol's address, a size keyword, a memory operand (`[rax]`,
    ///     `[rax+rdx]`, and the `disp[base]` order the corpus writes, `16[RSP]`), or a
    ///     class field: `CTask.rip[RSI]` is the field's offset in the class;
    ///   * `NAME::` labels inside the block, which JMP and Jcc reach;
    ///   * no data directives, no segments, no macros;
    ///   * nothing writes rsp or rbp: the frame this backend builds would be gone.
    fn asm_block(&mut self, tokens: &[Token]) {
        // A label inside the block - `NAME::` or `NAME:` - becomes a label of this
        // block's own, so two functions can use the same name. Forward jumps are why
        // every name is read before anything is emitted.
        // Every definition, in the order it is written, because a name may be defined
        // more than once in a block: `Adam/Gr/GrAsm.HC` writes `@@05:` twice in one block
        // and each jump reaches the next one after it. So a jump resolves to the first
        // definition that follows it, and to the last one before it when nothing follows -
        // which is how the corpus writes its loops.
        let mut labels: Vec<(String, usize, String)> = Vec::new();
        let mut i = 0;
        while i < tokens.len() {
            if let Some((name, used)) = asm_label(tokens, i) {
                self.asm_label_seq += 1;
                // A top-level block's labels are the functions of the file, so they keep
                // their names; inside a function a label is that block's own, because two
                // functions may write the same one. `@@05` has characters gas reads as its
                // own either way, so the emitted name spells them out.
                let emitted = if self.toplevel_asm && !name.starts_with("@@") {
                    symbol(&name)
                } else {
                    format!(
                        ".Lasm{}_{}",
                        self.asm_label_seq,
                        name.trim_start_matches('@')
                    )
                };
                labels.push((name.clone(), i, emitted));
                i += used;
                continue;
            }
            i += 1;
        }
        let mut start = 0;
        while start < tokens.len() {
            let mut end = start;
            // A statement ends at a `;` or at the end of its line. The lexer drops
            // newlines, so the line is read from the tokens' own positions: the corpus
            // writes one instruction per line and no `;` at all, and without this a whole
            // block arrived as one statement whose second word looked like an operand.
            // A line ending in a comma carries on, which is how the 23 wrapped operand
            // lists in the corpus are written.
            while end < tokens.len() && tokens[end].kind != Kind::Semicolon {
                if end > start
                    && tokens[end].span.start.line != tokens[end - 1].span.end.line
                    && (tokens[end - 1].kind != Kind::Comma
                        // A label starts a statement even after a line that ended in a
                        // comma, which is how `GrAsm.HC` writes a wrapped operand list
                        // followed by the label its jump reaches.
                        || asm_label(tokens, end).is_some())
                {
                    break;
                }
                end += 1;
            }
            let mut line = &tokens[start..end];
            // Where this statement began, before `start` moves on to the next one: a label
            // is looked up by the position it was written at.
            let stmt_start = start;
            if end < tokens.len() && tokens[end].kind == Kind::Semicolon {
                start = end + 1;
            } else {
                start = end;
            }
            if line.is_empty() {
                continue;
            }
            // A label: `TOP::` starts the rest of its line, which is the instruction
            // after it, so the label comes off the front and the line carries on. `base`
            // follows the line through the block so a jump can say where it stands.
            let mut base = stmt_start;
            while let Some((name, used)) = asm_label(line, 0) {
                match labels.iter().find(|(n, at, _)| *n == name && *at == base) {
                    Some((_, _, emitted)) => {
                        if self.toplevel_asm && !emitted.starts_with(".L") {
                            let _ = writeln!(self.out, ".globl {}", emitted);
                            // Each label of a top-level block is a routine of its own, so
                            // what is being compiled changes here: `RET1 N` is allowed
                            // when that routine drops its arguments.
                            self.current = emitted.clone();
                        }
                        let _ = writeln!(self.out, "{}:", emitted);
                    }
                    None => {
                        self.asm_refuse(line);
                        return;
                    }
                }
                line = &line[used..];
                base += used;
            }
            if line.is_empty() {
                continue;
            }
            let name = line[0].text.to_ascii_uppercase();
            // A data directive writes bytes into the instruction stream, which is how the
            // corpus puts a table in the middle of a function: `DU32 0x00027D00,0,0` is a
            // row of constants, and `DU8 "text",0` a string.
            if matches!(name.as_str(), "DU8" | "DU16" | "DU32" | "DU64") {
                let width = match name.as_str() {
                    "DU8" => ".byte",
                    "DU16" => ".word",
                    "DU32" => ".long",
                    _ => ".quad",
                };
                self.asm_data(width, &line[1..], &labels, base);
                continue;
            }
            let (least, most) = match asm_arity(&name) {
                Some(range) => range,
                None => {
                    self.error(
                        Span::default(),
                        format!(
                            "the asm block uses `{}`, which this backend does not write yet",
                            line[0].text
                        ),
                    );
                    return;
                }
            };
            let mut operands: Vec<(usize, &[Token])> = Vec::new();
            if most > 0 {
                let mut current = 1;
                let mut i = 1;
                while i <= line.len() {
                    if i == line.len() || line[i].kind == Kind::Comma {
                        // `RET` takes none or one operand, and an instruction with none
                        // written leaves nothing between the name and the end of the line.
                        if current < i {
                            operands.push((current, &line[current..i]));
                        }
                        current = i + 1;
                    }
                    i += 1;
                }
            } else if line.len() > 1 {
                // `NOP 5` is not a NOP with an operand this backend writes.
                operands.push((1, &line[1..]));
            }
            if operands.len() < least || operands.len() > most {
                let wants = if least == most {
                    format!("{}", least)
                } else {
                    format!("{} to {}", least, most)
                };
                self.error(
                    Span::default(),
                    format!(
                        "the asm instruction `{}` takes {} operand(s), and this block writes {}",
                        line[0].text,
                        wants,
                        operands.len()
                    ),
                );
                return;
            }
            let mut parts: Vec<String> = Vec::new();
            for (n, (at, op)) in operands.iter().enumerate() {
                let at = base + at;
                // A jump goes to a label of this block, not to an address this backend
                // would have to guess.
                if (name.starts_with('J') || name.starts_with("LOOP")) && n == 0 {
                    let target = match asm_name(op, 0) {
                        Some((written, used)) if used == op.len() => {
                            asm_resolve(&labels, &written, at)
                        }
                        _ => None,
                    };
                    match target {
                        Some(emitted) => {
                            parts.push(emitted);
                            continue;
                        }
                        None => {
                            self.error(
                                Span::default(),
                                format!(
                                    "the asm block jumps to `{}`, which is not a label in this block",
                                    op.iter().map(|t| t.text.as_str()).collect::<String>()
                                ),
                            );
                            return;
                        }
                    }
                }
                match self.asm_operand(op) {
                    Some(written) => {
                        // The first operand of a two-operand instruction is where the
                        // value goes: rsp and rbp hold this backend's frame. A naked
                        // function has no frame of ours, so its block may build its own.
                        if !self.naked && n == 0 && (written == "rsp" || written == "rbp") {
                            self.error(
                                Span::default(),
                                format!(
                                    "the asm block writes `{}`, and this backend's frame lives there",
                                    written
                                ),
                            );
                            return;
                        }
                        parts.push(written);
                    }
                    None => return,
                }
            }
            // The x87 arithmetic takes its first operand from the stack, and GNU as writes
            // the memory form with that operand left out: `FSUB ST0,U64 [RBX]` is
            // `fsub qword ptr [rbx]`, while `FMUL ST0,ST0` keeps both.
            if is_x87_arithmetic(&name) && parts.len() == 2 && parts[0] == "st(0)" {
                if parts[1].contains("ptr") || parts[1].starts_with('[') {
                    parts.remove(0);
                }
            }
            let mut text = parts.join(", ");
            // Some of the corpus's names are spelled differently by GNU as, and two of
            // them the table itself settles: `IRET` is 0xCF with REX.W in
            // `Compiler/OpCodes.DD`, so it is `iretq`, and `RETF` is 0xCB with no
            // modifier, which long mode reads as `retfq`. `RET1` is 0xC2 with a 16-bit
            // immediate, which is `ret <imm>`, and `SHL1`/`SHR1`/`SAL1` are the shift by
            // one with the count left out.
            let mut mnemonic = name.to_ascii_lowercase();
            let mut implied: Option<&str> = None;
            match name.as_str() {
                "IRET" => mnemonic = "iretq".to_string(),
                "RETF" => mnemonic = "retfq".to_string(),
                "RET1" => {
                    // `RET1 N` is a near return that also drops N bytes of arguments. That
                    // is the caller's job in the convention this backend's own callers use
                    // - arguments arrive in registers and the caller pops nothing - so a
                    // return that pops would take N bytes off the caller's frame.
                    if self.naked && text.trim() != "0" && !self.argpop.contains_key(&self.current) {
                        self.error(
                            Span::default(),
                            format!(
                                "the asm block returns with `{}`, and this backend's callers pass their arguments in registers and pop nothing",
                                text.trim()
                            ),
                        );
                        return;
                    }
                    mnemonic = "ret".to_string();
                }
                "SHL1" => {
                    mnemonic = "shl".to_string();
                    implied = Some("1");
                }
                "SHR1" => {
                    mnemonic = "shr".to_string();
                    implied = Some("1");
                }
                "SAL1" => {
                    mnemonic = "sal".to_string();
                    implied = Some("1");
                }
                // 0x9C and 0x9D carry the 32-bit operand size in the table, and in long
                // mode that same prefix means a 16-bit push. Which one the corpus means
                // is not something this backend will guess: the stack would move by the
                // wrong number of bytes and nothing would say so.
                "PUSHF" | "POPF" | "PUSHFD" | "POPFD" => {
                    self.error(
                        Span::default(),
                        format!(
                            "the asm block uses `{}`, and the flags push has a 16-bit and a 64-bit form in long mode; this backend will not guess which one is meant",
                            line[0].text
                        ),
                    );
                    return;
                }
                _ => {}
            }
            // `FSTSW` on its own is the `ax` form (0xDF 0xE0 in the table), and GNU as
            // will not write it without that operand.
            if (name == "FSTSW" || name == "FNSTSW") && text.is_empty() {
                text.push_str("ax");
            }
            if let Some(extra) = implied {
                if !text.is_empty() {
                    text.push_str(", ");
                }
                text.push_str(extra);
            }
            let _ = writeln!(
                self.out,
                "  {}{}",
                mnemonic,
                if text.is_empty() {
                    String::new()
                } else {
                    format!(" {}", text)
                }
            );
        }
    }

    /// One asm operand, or a refusal naming what was written. See `asm_block`.
    ///
    /// The corpus writes operands the way TempleOS's own assembler reads them: an
    /// optional size keyword (`U64`, `U8`, `DWORD`), then either a register, an
    /// immediate, `&name` for an address, `[rax]`/`[rax+rdx]`, or the `disp[base]` order
    /// (`16[RSP]`, `-8[RBP]`) which GNU as wants the other way round. The rendered text
    /// is GNU as Intel syntax, which is what this file already emits.
    fn asm_operand(&mut self, tokens: &[Token]) -> Option<String> {
        let mut rest = tokens;
        let mut size: Option<&'static str> = None;
        let mut segment: Option<&'static str> = None;
        // The size keyword and the segment override come in either order: the corpus
        // writes `FS:U64 CTask.last_except[RAX]` and `PUSH U64 GS:CCPU.addr[RAX]`.
        loop {
            let Some(first) = rest.first() else { break };
            if rest.len() >= 2 && first.kind == Kind::Ident && rest[1].kind == Kind::Colon {
                let word = first.text.to_ascii_uppercase();
                if word == "FS" || word == "GS" {
                    if segment.is_some() {
                        self.asm_refuse(tokens);
                        return None;
                    }
                    segment = Some(if word == "FS" { "fs" } else { "gs" });
                    rest = &rest[2..];
                    continue;
                }
            }
            if size.is_none() {
                let word = first.text.to_ascii_uppercase();
                let found = match word.as_str() {
                    "U8" | "I8" | "BYTE" => Some("byte ptr"),
                    "U16" | "I16" | "WORD" => Some("word ptr"),
                    "U32" | "I32" | "DWORD" => Some("dword ptr"),
                    "U64" | "I64" | "QWORD" => Some("qword ptr"),
                    _ => None,
                };
                if found.is_some() {
                    size = found;
                    rest = &rest[1..];
                    continue;
                }
            }
            break;
        }
        if rest.is_empty() {
            self.asm_refuse(tokens);
            return None;
        }
        // `&name` is the address of a symbol, and `&global.field` is that address plus
        // the field's offset.
        if rest[0].kind == Kind::Amp && rest.len() >= 2 && is_name(&rest[1]) {
            let end = dotted_end(rest, 1);
            if end != rest.len() {
                self.asm_refuse(rest);
                return None;
            }
            if end == 2 {
                return Some(format!("offset {}", symbol(&rest[1].text)));
            }
            let (base, offset) = self.asm_dotted(&rest[1..end])?;
            if base.is_empty() {
                self.error(
                    Span::default(),
                    format!(
                        "the asm block takes the address of `{}`, and that is a field offset, not an address",
                        rest[1..end].iter().map(|t| t.text.as_str()).collect::<String>()
                    ),
                );
                return None;
            }
            return Some(format!("offset {}", offset_text(&base, offset)));
        }
        // A bracketed memory operand.
        if rest[0].kind == Kind::LBracket {
            let inside = self.asm_address(&rest[1..])?;
            return Some(format!(
                "{}{}[{}]",
                size.map(|s| format!("{} ", s)).unwrap_or_default(),
                segment.map(|s| format!("{}:", s)).unwrap_or_default(),
                inside
            ));
        }
        // `disp[base]`: a displacement before the brackets is the same operand.
        if let Some(at) = rest.iter().position(|t| t.kind == Kind::LBracket) {
            let disp = self.asm_displacement(&rest[..at])?;
            let inside = self.asm_address(&rest[at + 1..])?;
            let joined = format!("{}+{}", inside, disp).replace("+-", "-");
            return Some(format!(
                "{}{}[{}]",
                size.map(|s| format!("{} ", s)).unwrap_or_default(),
                segment.map(|s| format!("{}:", s)).unwrap_or_default(),
                joined
            ));
        }
        // A segment override on anything that does not read memory would say nothing,
        // and this backend will not write an instruction whose prefix does nothing.
        if segment.is_some() {
            self.asm_refuse(tokens);
            return None;
        }
        // A class field on its own, or a difference between two of them, is a constant:
        // `MOV AX,CGDT.ds` is `mov ax,<offset>` and `MOV RAX,CMemUsed.size-CMemUsed.start`
        // is the distance between the fields.
        if is_name(&rest[0]) && rest.len() > 1 {
            let number = self.asm_constant(rest)?;
            return Some(format!(
                "{}{}",
                size.map(|s| format!("{} ", s)).unwrap_or_default(),
                number
            ));
        }
        if rest.len() == 1 {
            let token = &rest[0];
            if is_name(token) {
                if let Some(stack) = x87_register(&token.text) {
                    return Some(stack);
                }
            }
            if token.kind == Kind::Ident {
                let lower = token.text.to_ascii_lowercase();
                if is_register_name(&lower) {
                    return Some(lower);
                }
                if let Some(at) = sf_arg(&token.text) {
                    return Some(format!("{}", at));
                }
                if size.is_some() {
                    // A bare symbol with a size keyword is either the address or the
                    // value at it, and this backend cannot tell which from here.
                    self.error(
                        Span::default(),
                        format!(
                            "the asm block uses `{}` as a sized operand, and this backend cannot tell an address from the value at it",
                            token.text
                        ),
                    );
                    return None;
                }
                return Some(symbol(&token.text));
            }
            if token.kind == Kind::Int {
                if let Some(written) = self.asm_number(token) {
                    return Some(format!(
                        "{}{}",
                        size.map(|s| format!("{} ", s)).unwrap_or_default(),
                        written
                    ));
                }
                return None;
            }
        }
        self.asm_refuse(tokens);
        None
    }

    /// The inside of a memory operand: registers, integers, `&name`, a global's field
    /// and `+`/`-`/`*`.
    fn asm_address(&mut self, tokens: &[Token]) -> Option<String> {
        let mut out = String::new();
        let mut i = 0;
        while i < tokens.len() && tokens[i].kind != Kind::RBracket {
            let token = &tokens[i];
            // A name that is not a register names a global's field: `[gr.text_base]` is
            // the same address as `[&gr.text_base]`.
            if is_name(token) && !is_register_name(&token.text.to_ascii_lowercase()) {
                let end = dotted_end(tokens, i);
                if end > i + 1 {
                    let (base, offset) = self.asm_dotted(&tokens[i..end])?;
                    if base.is_empty() {
                        self.asm_refuse(tokens);
                        return None;
                    }
                    out.push_str(&offset_text(&base, offset));
                    i = end;
                    continue;
                }
                // A plain name in brackets is the memory at that symbol: `LEA RAX,
                // [R3_CALLBACK]` is how the corpus takes an address.
                out.push_str(&symbol(&token.text));
            }
            match token.kind {
                // `[&name]` is the memory at the symbol's address, which is what
                // `[name]` already means to the assembler, so the `&` comes off.
                Kind::Amp => {
                    if i + 1 >= tokens.len() || tokens[i + 1].kind != Kind::Ident {
                        self.asm_refuse(tokens);
                        return None;
                    }
                    let end = dotted_end(tokens, i + 1);
                    if end == i + 2 {
                        out.push_str(&symbol(&tokens[i + 1].text));
                    } else {
                        match self.asm_dotted(&tokens[i + 1..end])? {
                            (base, _) if base.is_empty() => {
                                self.error(
                                    Span::default(),
                                    format!(
                                        "the asm block takes the address of `{}`, and that is a field offset, not an address",
                                        tokens[i + 1..end].iter().map(|t| t.text.as_str()).collect::<String>()
                                    ),
                                );
                                return None;
                            }
                            (base, offset) => out.push_str(&offset_text(&base, offset)),
                        }
                    }
                    i = end;
                    continue;
                }
                Kind::Ident => out.push_str(&token.text.to_ascii_lowercase()),
                Kind::Int => {
                    let written = self.asm_number(token)?;
                    out.push_str(&written);
                }
                Kind::Plus => out.push('+'),
                Kind::Minus => out.push('-'),
                Kind::Star => out.push('*'),
                _ => {
                    self.asm_refuse(tokens);
                    return None;
                }
            }
            i += 1;
        }
        if out.is_empty() {
            self.asm_refuse(tokens);
            return None;
        }
        // `[rbp+-8]` is `[rbp-8]`, which is what a reader expects to see.
        Some(out.replace("+-", "-"))
    }

    /// A displacement before the brackets: a signed number, a symbol, or a class field
    /// (`CMemUsed.size-CMemUsed.start[RBX]` is the distance between two fields).
    fn asm_displacement(&mut self, tokens: &[Token]) -> Option<String> {
        let mut out = String::new();
        let mut i = 0;
        while i < tokens.len() {
            if is_name(&tokens[i]) {
                let end = dotted_end(tokens, i);
                if end > i + 1 {
                    let (base, offset) = self.asm_dotted(&tokens[i..end])?;
                    out.push_str(&offset_text(&base, offset));
                } else if let Some(at) = sf_arg(&tokens[i].text) {
                    // `SF_ARG1[RBP]` is the first argument's slot, which the corpus's own
                    // header gives as 0x10 (`Kernel/KernelA.HH:579`).
                    out.push_str(&format!("{}", at));
                } else {
                    out.push_str(&symbol(&tokens[i].text));
                }
                i = end;
                continue;
            }
            match tokens[i].kind {
                Kind::Int => out.push_str(&self.asm_number(&tokens[i])?),
                Kind::Minus => out.push('-'),
                Kind::Plus => out.push('+'),
                _ => {
                    self.asm_refuse(tokens);
                    return None;
                }
            }
            i += 1;
        }
        if out.is_empty() {
            self.asm_refuse(tokens);
            return None;
        }
        Some(out)
    }

    /// One data directive: the operands after `DU8`/`DU16`/`DU32`/`DU64`, written as the
    /// bytes they stand for. A string becomes its bytes, `N DUP(0)` becomes `.zero N`, and
    /// everything else is an expression this backend can put in the stream - an integer, a
    /// symbol's address, a class field's offset, a label, and `+`/`-` between them.
    fn asm_data(&mut self, width: &str, tokens: &[Token], labels: &[(String, usize, String)], at: usize) {
        if tokens.is_empty() {
            self.asm_refuse(tokens);
            return;
        }
        let mut items: Vec<&[Token]> = Vec::new();
        let mut depth = 0usize;
        let mut from = 0usize;
        for (i, tok) in tokens.iter().enumerate() {
            match tok.kind {
                Kind::LParen => depth += 1,
                Kind::RParen => depth = depth.saturating_sub(1),
                Kind::Comma if depth == 0 => {
                    items.push(&tokens[from..i]);
                    from = i + 1;
                }
                _ => {}
            }
        }
        items.push(&tokens[from..]);
        for item in items {
            if item.is_empty() {
                self.asm_refuse(tokens);
                return;
            }
            // A string is its bytes, which is exact whatever the escapes were.
            if item.len() == 1 && item[0].kind == Kind::Str {
                if width != ".byte" {
                    self.error(
                        Span::default(),
                        format!(
                            "the asm block writes the string `{}` with `{}`, and only `DU8` takes a string",
                            item[0].text, width
                        ),
                    );
                    return;
                }
                let bytes = asm_string_bytes(&item[0].text);
                let list: Vec<String> = bytes.iter().map(|b| format!("{}", b)).collect();
                let _ = writeln!(self.out, "  {} {}", width, list.join(","));
                continue;
            }
            // `N DUP(0)` is a zero fill.
            if item.len() == 5
                && item[0].kind == Kind::Int
                && item[1].text.eq_ignore_ascii_case("DUP")
                && item[2].kind == Kind::LParen
                && item[3].kind == Kind::Int
                && item[4].kind == Kind::RParen
            {
                if item[3].text.trim_start_matches('0') != "" {
                    self.error(
                        Span::default(),
                        format!(
                            "the asm block fills with `{} DUP({})`, and only a zero fill is written",
                            item[0].text, item[3].text
                        ),
                    );
                    return;
                }
                let _ = writeln!(self.out, "  .zero {}", item[0].text);
                continue;
            }
            match self.asm_data_expr(item, labels, at) {
                Some(text) => {
                    let _ = writeln!(self.out, "  {} {}", width, text);
                }
                None => return,
            }
        }
    }

    /// One expression inside a data directive.
    fn asm_data_expr(
        &mut self,
        tokens: &[Token],
        labels: &[(String, usize, String)],
        at: usize,
    ) -> Option<String> {
        let mut out = String::new();
        let mut i = 0;
        while i < tokens.len() {
            match tokens[i].kind {
                // `&name` is the symbol's address, and `&global.field` is that plus the
                // field's offset.
                Kind::Amp => {
                    if i + 1 >= tokens.len() || !is_name(&tokens[i + 1]) {
                        self.asm_refuse(tokens);
                        return None;
                    }
                    let end = dotted_end(tokens, i + 1);
                    if end == i + 2 {
                        out.push_str(&symbol(&tokens[i + 1].text));
                    } else {
                        let (base, offset) = self.asm_dotted(&tokens[i + 1..end])?;
                        out.push_str(&offset_text(&base, offset));
                    }
                    i = end;
                    continue;
                }
                Kind::Int => out.push_str(&self.asm_number(&tokens[i])?),
                Kind::Char => out.push_str(&format!("{}", asm_char_value(&tokens[i].text))),
                Kind::Plus => out.push('+'),
                Kind::Minus => out.push('-'),
                _ if is_name(&tokens[i]) => {
                    // A label, a symbol, or a class field's offset.
                    let end = dotted_end(tokens, i);
                    if end > i + 1 {
                        let (base, offset) = self.asm_dotted(&tokens[i..end])?;
                        out.push_str(&offset_text(&base, offset));
                        i = end;
                        continue;
                    }
                    match asm_name(tokens, i) {
                        Some((written, used)) if used > 1 => {
                            match asm_resolve(labels, &written, at) {
                                Some(emitted) => out.push_str(&emitted),
                                None => out.push_str(&symbol(&written)),
                            }
                            i += used;
                            continue;
                        }
                        _ => out.push_str(&symbol(&tokens[i].text)),
                    }
                    i = 1;
                    continue;
                }
                _ => {
                    self.asm_refuse(tokens);
                    return None;
                }
            }
            i += 1;
        }
        if out.is_empty() {
            self.asm_refuse(tokens);
            return None;
        }
        Some(out)
    }

    /// A constant an asm operand can name on its own: a class field's offset, a
    /// difference between two of them (`CMemUsed.size-CMemUsed.start`), or an integer,
    /// with `+` and `-` between them. A global's field is refused here: without
    /// brackets it is either the address or the value at it, and this backend cannot
    /// tell which from where it stands.
    fn asm_constant(&mut self, tokens: &[Token]) -> Option<String> {
        let written: String = tokens.iter().map(|t| t.text.as_str()).collect();
        let mut out = String::new();
        let mut i = 0;
        while i < tokens.len() {
            if is_name(&tokens[i]) {
                let end = dotted_end(tokens, i);
                if end == i + 1 {
                    self.asm_refuse(tokens);
                    return None;
                }
                    match self.asm_dotted_at(&tokens[i..end]) {
                        Ok((base, _)) if !base.is_empty() => {
                            self.error(
                                Span::default(),
                                format!(
                                    "the asm block uses `{}` as an operand, and this backend cannot tell an address from the value at it",
                                    written
                                ),
                            );
                            return None;
                        }
                        Ok((_, offset)) => out.push_str(&format!("{}", offset)),
                        Err(reason) => {
                            self.error(Span::default(), reason);
                            return None;
                        }
                    }
                i = end;
                continue;
            }
            match tokens[i].kind {
                Kind::Int => out.push_str(&self.asm_number(&tokens[i])?),
                Kind::Plus => out.push('+'),
                Kind::Minus => out.push('-'),
                _ => {
                    self.asm_refuse(tokens);
                    return None;
                }
            }
            i += 1;
        }
        if out.is_empty() {
            self.asm_refuse(tokens);
            return None;
        }
        Some(out)
    }

    /// A dotted name in an asm operand: `CTask.rip` is the offset of `rip` in class
    /// `CTask`, and `gr.text_base` is that offset on top of the global `gr`. The
    /// corpus reads both that way - `MOV RAX,U64 CTask.rip[RSI]`, `MOV AX,CGDT.ds`,
    /// `ADD RDI,U64 [&gr.text_base]` - so the field's own layout offset is the number
    /// to emit, not a symbol the assembler would have to find.
    fn asm_dotted(&mut self, tokens: &[Token]) -> Option<(String, i64)> {
        match self.asm_dotted_at(tokens) {
            Ok(found) => Some(found),
            Err(reason) => {
                self.error(Span::default(), reason);
                None
            }
        }
    }

    /// The symbol a dotted name sits on (empty when it started at a class name) and
    /// the offset the fields add up to.
    fn asm_dotted_at(&self, tokens: &[Token]) -> Result<(String, i64), String> {
        let written: String = tokens.iter().map(|t| t.text.as_str()).collect();
        let head = tokens[0].text.as_str();
        let (base, mut ty) = match self
            .globals
            .get(head)
            .and_then(|variants| self.pick_by_file(variants.iter().map(|d| (&d.file, &d.ty))))
        {
            Some(ty) => (symbol(head), ty.clone()),
            None => match self.prelude_globals.get(head) {
                Some(ty) => (symbol(head), ty.clone()),
                None => (
                    String::new(),
                    Type {
                        base: head.to_string(),
                        pointers: 0,
                        array: None,
                        more: Vec::new(),
                        span: Span::default(),
                    },
                ),
            },
        };
        if ty.pointers > 0 || ty.array.is_some() || !self.layouts.contains_key(&ty.base) {
            return Err(format!(
                "the asm block names `{}`, and `{}` is neither a class nor a global this file lays out",
                written, head
            ));
        }
        let mut offset = 0i64;
        let mut i = 1;
        while i < tokens.len() {
            if i + 1 >= tokens.len() || tokens[i].kind != Kind::Dot || !is_name(&tokens[i + 1]) {
                return Err(format!(
                    "the asm block uses the operand `{}`, which this backend does not write yet",
                    written
                ));
            }
            let name = tokens[i + 1].text.as_str();
            match self.field(&ty.base, name) {
                Some((off, field_ty)) => {
                    offset += off;
                    ty = field_ty;
                }
                None => {
                    return Err(format!(
                        "the asm block names `{}.{}`, and `{}` has no field `{}`",
                        ty.base, name, ty.base, name
                    ));
                }
            }
            i += 2;
        }
        Ok((base, offset))
    }

    /// An integer immediate, as written.
    fn asm_number(&mut self, token: &Token) -> Option<String> {
        let written = token.text.replace('_', "");
        let reads = if let Some(hex) = written
            .strip_prefix("0x")
            .or_else(|| written.strip_prefix("0X"))
        {
            i64::from_str_radix(hex, 16).is_ok() || u64::from_str_radix(hex, 16).is_ok()
        } else {
            written.parse::<i64>().is_ok() || written.parse::<u64>().is_ok()
        };
        if reads {
            return Some(written);
        }
        self.error(
            Span::default(),
            format!(
                "the asm block uses the number `{}`, which this backend does not read",
                token.text
            ),
        );
        None
    }

    fn asm_refuse(&mut self, tokens: &[Token]) {
        let written: String = tokens.iter().map(|t| t.text.as_str()).collect();
        self.error(
            Span::default(),
            format!(
                "the asm block uses the operand `{}`, which this backend does not write yet",
                written
            ),
        );
    }

    fn span_of(&self, _stmt: &Stmt) -> Span {
        Span::default()
    }

    /// `++x` or `--x`: load the operand, step it, store it back, leave the new value
    /// in rax. The size comes from the operand's type, so a U8 field steps one byte.
    /// How far `x++` moves. A pointer steps by what it points at, so `s++` on a `U8 *`
    /// moves one byte; stepping by the pointer's own eight bytes walked off the end of
    /// every string.
    fn step_size(&self, expr: &Expr) -> i64 {
        let Some(ty) = self.expr_type(expr) else {
            return 8;
        };
        if ty.pointers > 0 {
            let mut pointee = ty.clone();
            pointee.pointers -= 1;
            pointee.array = None;
            return self.size_of_ty(&pointee).max(1);
        }
        // A number steps by one, whatever its width.
        1
    }

    fn pre_step(&mut self, inner: &Expr, delta: i64) {
        let size = self.step_size(inner);
        self.lvalue_from = "prestep";
        if !self.lvalue_addr(inner) {
            return;
        }
        self.out.push_str("  mov rcx, rax\n");
        if size == 1 {
            self.out.push_str("  movzx rax, byte ptr [rcx]\n");
        } else if size == 2 {
            self.out.push_str("  movzx rax, word ptr [rcx]\n");
        } else if size == 4 {
            self.out.push_str("  movsxd rax, dword ptr [rcx]\n");
        } else {
            self.out.push_str("  mov rax, [rcx]\n");
        }
        let _ = writeln!(self.out, "  add rax, {}", delta);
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

    /// The format HolyC prints a value with when the statement gives none: `"" x;`
    /// has an empty literal in front to make it a print, and nothing after the value
    /// to say how to print it. An integer is decimal, a float is `%f`, and a `U8*` is
    /// the text it points at. A shape this cannot name stays a refusal, because the
    /// wrong format prints a number that looks plausible and is not the value.
    fn default_print_format(&self, value: &Expr) -> Option<Expr> {
        let ty = self.expr_type(value)?;
        let base = ty.base.as_str();
        let text = if ty.pointers > 0 {
            match base {
                "U8" | "I8" => "%s",
                _ => return None,
            }
        } else if self.is_sse_scalar(&ty) {
            "%f"
        } else {
            match base {
                "I64" | "U64" | "I0" | "U0" => "%ld",
                "I8" | "I16" | "I32" | "U8" | "U16" | "U32" | "Bool" => "%d",
                _ => return None,
            }
        };
        Some(Expr::Str(text.to_string()))
    }

    /// The expression a print statement's format comes from: a literal, or - HolyC's
    /// runtime-format idiom `"" msg,dft;` - the value that follows an empty literal.
    /// A non-empty literal joined with a value is a real concatenation and stays a
    /// refusal: the backend would have to build a new string to print.
    fn print_format(&self, first: &Expr) -> Option<Expr> {
        match first {
            Expr::Str(_) => Some(first.clone()),
            Expr::Concat(parts) => {
                let mut joined = String::new();
                let mut runtime: Option<Expr> = None;
                for part in parts {
                    match part {
                        Expr::Str(text) | Expr::DolDoc(text) => joined.push_str(text),
                        other => {
                            if runtime.is_some() || !joined.is_empty() {
                                return None;
                            }
                            runtime = Some(other.clone());
                        }
                    }
                }
                match runtime {
                    Some(expr) => Some(expr),
                    None => Some(Expr::Str(joined)),
                }
            }
            _ => None,
        }
    }

    /// HolyC's integer conversions are all 64-bit: `%d`, `%u`, `%x` and `%X` read
    /// the argument as an `I64` (TempleOS `Kernel/StrPrint.HC`, `case 'd'`:
    /// `m=argv[cur_arg++]; if (m(I64)<0) ...`). The host's printf reads them as a
    /// 32-bit `int`, so `"%d\n",x;` printed the low half of a 64-bit value - a
    /// number that looks plausible and is not the value. Each conversion is given
    /// the length the argument actually has: `%d` on an `I64` becomes `%ld`, and
    /// a conversion the source already widened is left alone.
    fn c_format(&self, fmt: &str, args: &[Expr]) -> String {
        let ch: Vec<char> = fmt.chars().collect();
        let mut out = String::with_capacity(fmt.len() + 8);
        let mut arg = 0usize;
        let mut i = 0usize;
        while i < ch.len() {
            if ch[i] != '%' {
                out.push(ch[i]);
                i += 1;
                continue;
            }
            // `%%` is a literal percent and takes no argument.
            if i + 1 < ch.len() && ch[i + 1] == '%' {
                out.push_str("%%");
                i += 2;
                continue;
            }
            let start = i;
            i += 1;
            while i < ch.len() && "-+ 0#'".contains(ch[i]) {
                i += 1;
            }
            // A `*` width or precision takes an argument of its own, ahead of the
            // one the conversion itself reads.
            if i < ch.len() && ch[i] == '*' {
                arg += 1;
                i += 1;
            }
            while i < ch.len() && ch[i].is_ascii_digit() {
                i += 1;
            }
            if i < ch.len() && ch[i] == '.' {
                i += 1;
                if i < ch.len() && ch[i] == '*' {
                    arg += 1;
                    i += 1;
                }
                while i < ch.len() && ch[i].is_ascii_digit() {
                    i += 1;
                }
            }
            let mut widened = false;
            while i < ch.len() && "hlLqjzt".contains(ch[i]) {
                widened = true;
                i += 1;
            }
            if i >= ch.len() {
                out.extend(ch[start..].iter());
                break;
            }
            let conv = ch[i];
            // An eight-byte argument: a 64-bit integer, or a pointer, which HolyC
            // prints as the number it is.
            let wide = matches!(args.get(arg).and_then(|e| self.expr_type(e)), Some(t)
                if t.array.is_none()
                    && (t.pointers > 0
                        || matches!(t.base.as_str(), "I64" | "U64" | "I0" | "U0")));
            let width = matches!(conv, 'd' | 'i' | 'u' | 'x' | 'X' | 'o');
            out.extend(ch[start..i].iter());
            if !widened && wide && width {
                out.push('l');
            }
            out.push(conv);
            i += 1;
            arg += 1;
        }
        out
    }

    /// Place a variadic call the way the print statement does: the format string in
    /// `rdi`, then each argument by its type - a float in the next vector register,
    /// everything else in the next integer one, past the registers on the stack -
    /// with `al` counting the vector registers used.
    ///
    /// HolyC's print statement is this, written without the word `printf`. A direct
    /// `printf(...)` call is the same thing spelled out, so it is emitted here
    /// rather than refused: the two must not drift apart, because a `%f` read from
    /// an integer register prints 0.000000 and says nothing.
    fn variadic_print_call(&mut self, list: &[Expr]) {
        // A literal format is rewritten for the arguments it actually has. A format
        // computed at run time cannot be, and keeps the width it was given.
        let patched = match list.first() {
            Some(Expr::Str(fmt)) => {
                let new = self.c_format(fmt, &list[1..]);
                if new == *fmt {
                    None
                } else {
                    Some(new)
                }
            }
            _ => None,
        };
        let owned: Option<Vec<Expr>> = patched.map(|fmt| {
            let mut v = vec![Expr::Str(fmt)];
            v.extend(list[1..].iter().cloned());
            v
        });
        let list: &[Expr] = owned.as_deref().unwrap_or(list);
        const ARG_REGS: [&str; 6] = ["rdi", "rsi", "rdx", "rcx", "r8", "r9"];
        let mut dest: Vec<Option<String>> = Vec::new();
        let mut ints = 0usize;
        let mut floats = 0usize;
        for arg in list.iter() {
            let is_float = !matches!(arg, Expr::Str(_))
                && matches!(self.expr_type(arg), Some(t)
                    if t.pointers == 0 && t.array.is_none()
                        && (t.base == "F64" || t.base == "F32"));
            if is_float {
                // Past xmm7 a float goes on the stack, the way C does it; it does
                // not fall back to an integer register.
                if floats < 8 {
                    dest.push(Some(format!("xmm{}", floats)));
                    floats += 1;
                } else {
                    dest.push(None);
                }
            } else if ints < ARG_REGS.len() {
                dest.push(Some(ARG_REGS[ints].to_string()));
                ints += 1;
            } else {
                dest.push(None);
            }
        }
        let on_stack: Vec<usize> = (0..list.len()).filter(|i| dest[*i].is_none()).collect();
        let pad = (on_stack.len() + self.stack_extra) % 2;
        if pad == 1 {
            // Keep rsp 16-byte aligned at the call: printf reads a double with a
            // 16-byte-aligned move and faults otherwise.
            self.out.push_str("  sub rsp, 8\n");
            self.stack_extra += 1;
        }
        // Every word this call holds on the stack has to be counted while its
        // arguments are evaluated, because an argument can itself be a call:
        // `printf("%ld\n", run(6))` pushes the format first, and `run` was then
        // entered with rsp eight bytes off 16, so the `printf` inside it faulted
        // in an aligned move. The count is what a nested call pads against.
        for &i in on_stack.iter().rev() {
            self.expr(&list[i]);
            self.out.push_str("  push rax\n");
            self.stack_extra += 1;
        }
        for (i, arg) in list.iter().enumerate() {
            if dest[i].is_none() {
                continue;
            }
            self.expr(arg);
            self.out.push_str("  push rax\n");
            self.stack_extra += 1;
        }
        for i in (0..list.len()).rev() {
            match &dest[i] {
                Some(reg) if reg.starts_with("xmm") => {
                    let _ = writeln!(self.out, "  pop rax\n  movq {}, rax", reg);
                    self.stack_extra -= 1;
                }
                Some(reg) => {
                    let _ = writeln!(self.out, "  pop {}", reg);
                    self.stack_extra -= 1;
                }
                None => {}
            }
        }
        let _ = writeln!(self.out, "  mov al, {}\n  call printf", floats);
        if !on_stack.is_empty() || pad == 1 {
            let _ = writeln!(self.out, "  add rsp, {}", 8 * (on_stack.len() + pad));
            self.stack_extra -= on_stack.len() + pad;
        }
    }

    /// The label index of a string literal, adding it to .rodata if it is new.
    fn intern(&mut self, value: &str) -> usize {
        if let Some(i) = self.strings.iter().position(|s| s == value) {
            i
        } else {
            self.strings.push(value.to_string());
            self.strings.len() - 1
        }
    }

    /// Is this name a global of this program? A pointer initialiser may take its
    /// address, and an address the program never declared is not an address.
    fn is_global(&self, name: &str) -> bool {
        self.global_type(name).is_some()
    }

    /// Put a string literal in .rodata and leave its address in rax.
    fn text(&mut self, value: &str) {
        let label = self.intern(value);
        let _ = writeln!(self.out, "  lea rax, [rip+.Lstr{}]", label);
    }

}

/// The names HolyC gives its own types. A header may define a class of the same
/// name, but the built-in meaning wins.
pub fn is_builtin_name(name: &str) -> bool {
    matches!(
        name,
        "I0" | "I8"
            | "I16"
            | "I32"
            | "I64"
            | "U0"
            | "U8"
            | "U16"
            | "U32"
            | "U64"
            | "F32"
            | "F64"
            | "Bool"
    )
}

/// Size in bytes of a type in this subset. A pointer is 8, an array is its element
/// size times its length, and an unknown name is 8 because every value the backend
/// handles today is a machine word. A class is laid out by the backend itself; see
/// `Codegen::layout`.
/// What a global's initialiser puts in a slot: a number, or the address of
/// something the assembler can name - a string literal, a function, a global.
/// A pointer array filled with text is the shape that used to be written as zeros.
#[derive(Clone)]
enum SlotValue {
    Num(i64),
    Label(String),
}

/// The width a slot of this size is written at, in bytes. A slot of a size no
/// directive matches is written as a word, which is what an unresolved class is.
fn slot_width(size: i64) -> u8 {
    match size {
        1 => 1,
        2 => 2,
        4 => 4,
        _ => 8,
    }
}

/// Flatten an initialiser list into the values it writes, in order. `{{1,2},3}` and
/// `1,2,3` both come out as three values, which is how C fills an array of classes
/// from a flat list, and HolyC follows C here.
fn flatten_init(expr: &Expr, out: &mut Vec<Expr>) {
    match expr {
        Expr::Init(items) | Expr::Comma(items) => {
            for item in items {
                flatten_init(item, out);
            }
        }
        other => out.push(other.clone()),
    }
}

pub fn size_of(ty: &Type) -> i64 {
    if ty.pointers > 0 {
        return 8;
    }
    // A class is laid out by the backend; see Codegen::layout.
    let element = match ty.base.as_str() {
        "U8" | "I8" | "Bool" => 1,
        "U16" | "I16" => 2,
        // `F32` is carried as a double. The backend has one float path, and storing a
        // four-byte slot while the arithmetic reads eight was silently wrong: `F32 a;
        // a=1.5; if (a==1.5)` was false. Being eight bytes is not the C ABI's F32, so
        // it is written down in the README rather than left to surprise anyone.
        "U32" | "I32" => 4,
        "F32" => 8,
        _ => 8,
    };
    match ty.array {
        // Zero is an array whose length is not a literal: one element is the size
        // this backend can stand behind. Every dimension after the first counts too.
        Some(n) => {
            let mut total = element * (n.max(1) as i64);
            for d in &ty.more {
                total *= (*d).max(1) as i64;
            }
            total
        }
        None => element,
    }
}

/// The name the assembler sees for a HolyC global or function.
///
/// HolyC has one namespace and no reserved words for registers, so `dx` is an
/// ordinary global in `Demo/Graphics/Bounce.HC` and the x86-64 name of a register at
/// the same time. `lea rax, [rip+dx]` is not an address the assembler will accept, and
/// twelve files that "compiled" produced text gcc refused. A name that collides is
/// prefixed, always the same way, so the file still links against itself.
/// Every label in a top-level block that ends in `RET1 N`, with its N: those labels are the
/// file's routines, and a routine that ends that way drops its own arguments.
fn toplevel_argpop(tokens: &[Token]) -> Vec<(String, i64)> {
    let mut out: Vec<(String, i64)> = Vec::new();
    let mut current: Option<String> = None;
    let mut i = 0;
    while i < tokens.len() {
        // One statement, read the way `asm_block` reads it.
        let mut end = i;
        while end < tokens.len() && tokens[end].kind != Kind::Semicolon {
            if end > i
                && tokens[end].span.start.line != tokens[end - 1].span.end.line
                && (tokens[end - 1].kind != Kind::Comma || asm_label(tokens, end).is_some())
            {
                break;
            }
            end += 1;
        }
        let mut line = &tokens[i..end];
        let mut named = None;
        while let Some((name, used)) = asm_label(line, 0) {
            named = Some(name);
            line = &line[used..];
        }
        if let Some(name) = named {
            current = Some(name);
        }
        if line.len() == 2 && line[0].text.eq_ignore_ascii_case("RET1") && line[1].kind == Kind::Int {
            if let (Some(name), Ok(n)) = (current.clone(), line[1].text.parse::<i64>()) {
                out.push((name, n));
            }
        }
        i = if end < tokens.len() && tokens[end].kind == Kind::Semicolon {
            end + 1
        } else {
            end
        };
    }
    out
}

/// The `N` of a `RET1 N` that ends a body which is solely one asm block building its own
/// frame, which is what makes the function's callers push the arguments. `None` when the
/// body is anything else, or when the last statement is not a `RET1` with a number.
fn naked_ret1(body: &Stmt) -> Option<i64> {
    let tokens = match body {
        Stmt::Asm(tokens) => tokens.as_slice(),
        Stmt::Block(stmts) if stmts.len() == 1 => match &stmts[0] {
            Stmt::Asm(tokens) => tokens.as_slice(),
            _ => return None,
        },
        _ => return None,
    };
    if !asm_builds_frame(tokens) {
        return None;
    }
    // The last statement of the block, read the way `asm_block` reads one.
    let mut last: &[Token] = &[];
    let mut i = 0;
    while i < tokens.len() {
        let mut end = i;
        while end < tokens.len() && tokens[end].kind != Kind::Semicolon {
            if end > i
                && tokens[end].span.start.line != tokens[end - 1].span.end.line
                && (tokens[end - 1].kind != Kind::Comma || asm_label(tokens, end).is_some())
            {
                break;
            }
            end += 1;
        }
        if end > i {
            last = &tokens[i..end];
        }
        i = if end < tokens.len() && tokens[end].kind == Kind::Semicolon {
            end + 1
        } else {
            end
        };
    }
    let mut line = last;
    while let Some((_, used)) = asm_label(line, 0) {
        line = &line[used..];
    }
    if line.len() == 2 && line[0].text.eq_ignore_ascii_case("RET1") && line[1].kind == Kind::Int {
        return line[1].text.parse::<i64>().ok();
    }
    None
}

/// Whether a block builds a frame the way a routine does: `PUSH RBP`, then `MOV RBP,RSP`,
/// and a `POP RBP` after it. Only that shape makes its function naked, because only that
/// shape leaves the caller's frame as it found it. A block that writes `rsp` or `rbp` some
/// other way - `MOV RSP,5` - is not a frame and stays refused by the ordinary rule, which is
/// the one thing that keeps a block from destroying the stack under its own function.
fn asm_builds_frame(tokens: &[Token]) -> bool {
    let mut pushed = false;
    let mut set = false;
    let mut popped = false;
    let mut i = 0;
    while i < tokens.len() {
        // One statement: up to a `;` or the end of its line, the way `asm_block` reads it.
        let mut end = i;
        while end < tokens.len() && tokens[end].kind != Kind::Semicolon {
            if end > i
                && tokens[end].span.start.line != tokens[end - 1].span.end.line
                && (tokens[end - 1].kind != Kind::Comma || asm_label(tokens, end).is_some())
            {
                break;
            }
            end += 1;
        }
        let mut line = &tokens[i..end];
        while let Some((_, used)) = asm_label(line, 0) {
            line = &line[used..];
        }
        if line.len() == 2 && is_name(&line[1]) {
            let name = line[0].text.to_ascii_uppercase();
            let operand = line[1].text.to_ascii_lowercase();
            if name == "PUSH" && operand == "rbp" {
                pushed = true;
            } else if name == "POP" && operand == "rbp" {
                popped = true;
            }
        }
        if line.len() == 4 && is_name(&line[1]) && line[2].kind == Kind::Comma {
            let name = line[0].text.to_ascii_uppercase();
            if name == "MOV"
                && line[1].text.eq_ignore_ascii_case("RBP")
                && line[3].text.eq_ignore_ascii_case("RSP")
            {
                set = true;
            }
        }
        // A statement ends at a `;` or at the start of the next line, and only the `;`
        // is consumed with it.
        i = if end < tokens.len() && tokens[end].kind == Kind::Semicolon {
            end + 1
        } else {
            end
        };
    }
    pushed && set && popped
}

/// The bytes of a string literal as the source wrote it: the quotes come off and the
/// escapes this language has are decoded, which is what `parser::unescape` does for a
/// string in an expression. A data directive has to write the same bytes the string would
/// have as a value, so the two must agree.
fn asm_string_bytes(text: &str) -> Vec<u8> {
    let inner = text.trim_start_matches('"').trim_end_matches('"');
    let mut out: Vec<u8> = Vec::new();
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        let value = if c != '\\' {
            c
        } else {
            match chars.next() {
                Some('n') => '\n',
                Some('t') => '\t',
                Some('r') => '\r',
                Some('0') => '\0',
                Some('a') => '\u{7}',
                Some('b') => '\u{8}',
                Some('f') => '\u{c}',
                Some('v') => '\u{b}',
                Some(other) => other,
                None => '\\',
            }
        };
        let mut buf = [0u8; 4];
        out.extend_from_slice(value.encode_utf8(&mut buf).as_bytes());
    }
    out
}

/// The value of a character literal, which is what a data directive writes for `'a'`.
fn asm_char_value(text: &str) -> i64 {
    let inner = text
        .strip_prefix('\'')
        .and_then(|t| t.strip_suffix('\''))
        .unwrap_or(text);
    let mut chars = inner.chars();
    match chars.next() {
        Some('\\') => match chars.next() {
            Some('n') => 10,
            Some('t') => 9,
            Some('r') => 13,
            Some('0') => 0,
            Some('a') => 7,
            Some('b') => 8,
            Some('f') => 12,
            Some('v') => 11,
            Some('\\') => 92,
            Some('\'') => 39,
            Some('"') => 34,
            Some('$') => 36,
            Some(other) => other as i64,
            None => 0,
        },
        Some(c) => c as i64,
        None => 0,
    }
}

/// The label a jump at `at` reaches: the first definition of that name after it, and the
/// last one before it when the block has nothing after it. A name the block never defines
/// has no target, and the caller refuses the jump rather than inventing one.
fn asm_resolve(labels: &[(String, usize, String)], name: &str, at: usize) -> Option<String> {
    if let Some((_, _, emitted)) = labels.iter().find(|(n, pos, _)| n == name && *pos > at) {
        return Some(emitted.clone());
    }
    labels
        .iter()
        .rev()
        .find(|(n, pos, _)| n == name && *pos < at)
        .map(|(_, _, emitted)| emitted.clone())
}

/// The frame-relative argument names the corpus's headers define: `SF_ARG1` is `0x10`,
/// `SF_ARG2` is `0x18`, and so on (`TempleOSCD/Kernel/KernelA.HH:579-584`). They are
/// compiler-supplied constants, not symbols, so an asm operand that names one is a
/// displacement from rbp rather than something the linker should find.
fn sf_arg(name: &str) -> Option<i64> {
    let upper = name.to_ascii_uppercase();
    let rest = upper.strip_prefix("SF_ARG")?;
    let n: i64 = rest.parse().ok()?;
    if (1..=16).contains(&n) {
        Some(16 + 8 * (n - 1))
    } else {
        None
    }
}

/// `ST0`..`ST7`, and a bare `ST`, as the x87 stack register GNU as spells `st(0)`.
fn x87_register(name: &str) -> Option<String> {
    let lower = name.to_ascii_lowercase();
    let rest = lower.strip_prefix("st")?;
    if rest.is_empty() {
        return Some("st(0)".to_string());
    }
    match rest.parse::<u8>() {
        Ok(n) if n < 8 => Some(format!("st({})", n)),
        _ => None,
    }
}

/// The x87 instructions whose first operand is the stack top, which GNU as leaves out of
/// the memory form.
fn is_x87_arithmetic(name: &str) -> bool {
    matches!(
        name,
        "FADD" | "FSUB" | "FSUBR" | "FMUL" | "FDIV" | "FDIVR" | "FCOM" | "FCOMP"
    )
}

/// The label written at `from`: `NAME:` or `NAME::`, and the corpus's numeric local
/// labels `@@05:` / `@@10:`, which are three tokens before their colon (`@`, `@`, `05`).
/// Returns the name and how many tokens the name and its colon take, so a label and the
/// instruction after it on the same line can both be read.
fn asm_label(tokens: &[Token], from: usize) -> Option<(String, usize)> {
    let (name, used) = asm_name(tokens, from)?;
    match tokens.get(from + used) {
        Some(tok) if tok.kind == Kind::Colon || tok.kind == Kind::ColonColon => {
            // `FS:[0]` is a segment override on the operand after it, not a label: a
            // segment name with one colon is never a definition here, and a label written
            // that way would be `FS::`.
            let segment = matches!(
                name.to_ascii_uppercase().as_str(),
                "FS" | "GS" | "CS" | "DS" | "ES" | "SS"
            );
            if segment && tok.kind == Kind::Colon {
                return None;
            }
            Some((name, used + 1))
        }
        _ => None,
    }
}

/// The name written at `from`, with no colon after it: the same shape a jump writes when it
/// names its target, which is why the label and the reference read the name one way.
fn asm_name(tokens: &[Token], from: usize) -> Option<(String, usize)> {
    match tokens.get(from) {
        Some(tok) if tok.kind == Kind::Ident => Some((tok.text.clone(), 1)),
        Some(tok) if tok.kind == Kind::At => {
            let three = tokens.get(from..from + 3)?;
            if three[1].kind == Kind::At && three[2].kind == Kind::Int {
                Some((format!("@@{}", three[2].text), 3))
            } else {
                None
            }
        }
        _ => None,
    }
}

/// How many operands an asm instruction takes, at least and at most, as the corpus's own
/// table spells them in `Compiler/OpCodes.DD`. The range is wide only where that table has
/// more than one form: `IMUL` is written with one, two or three operands, and `RET` with
/// none or one. A name this table does not hold is refused by name rather than written
/// out, because an instruction this backend cannot count the operands of is one it does
/// not understand.
fn asm_arity(name: &str) -> Option<(usize, usize)> {
    let range = match name {
        "NOP" | "LEAVE" | "CLI" | "STI" | "CLD" | "STD" | "HLT" | "WAIT" | "FWAIT" | "XLATB"
        | "CDQ" | "CQO" | "CBW" | "CWDE" | "CDQE" | "CWD" | "LAHF" | "SAHF" | "IRET" | "RETF"
        | "INT3" | "PAUSE" | "CPUID" | "RDMSR" | "WRMSR" | "RDTSC" | "LOCK" | "PUSHF"
        | "POPF" | "PUSHFD" | "POPFD"
        // The string instructions take no operands: they work on rsi, rdi and rcx.
        | "LODSB" | "LODSW" | "LODSD" | "LODSQ" | "STOSB" | "STOSW" | "STOSD" | "STOSQ"
        | "MOVSB" | "MOVSW" | "MOVSD" | "MOVSQ" | "SCASB" | "SCASW" | "SCASD" | "SCASQ"
        | "CMPSB" | "CMPSW" | "CMPSD" | "CMPSQ" => (0, 0),
        "RET" => (0, 1),
        "IMUL" => (1, 3),
        "PUSH" | "POP" | "INC" | "DEC" | "NEG" | "NOT" | "MUL" | "DIV" | "IDIV" | "CALL"
        | "JMP" | "LOOP" | "LOOPE" | "LOOPNE" | "INT" | "RET1" | "SHL1" | "SHR1" | "SAL1"
        | "JC" | "JNC" | "JO" | "JNO" | "JS" | "JNS" | "JP" | "JNP" | "JPE" | "JPO" | "JE"
        | "JNE" | "JZ" | "JNZ" | "JL" | "JLE" | "JG" | "JGE" | "JB" | "JBE" | "JA" | "JAE"
        | "JCXZ" | "JECXZ" | "JRCXZ" => (1, 1),
        "MOV" | "ADD" | "SUB" | "ADC" | "SBB" | "XOR" | "AND" | "OR" | "CMP" | "TEST"
        | "XCHG" | "LEA" | "MOVZX" | "MOVSX" | "MOVSXD" | "BT" | "BTS" | "BTR" | "BTC"
        | "SHL" | "SHR" | "SAR" | "SAL" | "ROL" | "ROR" | "RCL" | "RCR" | "SHLD" | "SHRD"
        | "CMPXCHG" => (2, 2),
        // x87. The corpus writes the stack operands out - `FMUL ST0,ST0`, `FADDP ST1,ST0` -
        // and the memory forms with a size keyword, which is what GNU as wants too.
        "FINCSTP" | "FDECSTP" | "FLD1" | "FLDZ" | "FLDPI" | "FLDL2E" | "FLDL2T" | "FLDLG2"
        | "FLDLN2" | "FCHS" | "FABS" | "FSQRT" | "FTST" | "FXAM" | "FPATAN" | "FPTAN" | "FSIN"
        | "FCOS" | "FSINCOS" | "F2XM1" | "FYL2X" | "FSCALE" | "FRNDINT" | "FNINIT" | "FCOMPP"
        | "FUCOMPP" => (0, 0),
        "FLD" | "FST" | "FSTP" | "FILD" | "FIST" | "FISTP" | "FISTTP" | "FFREE" | "FLDCW"
        | "FNSTCW" | "FLDENV" | "FNSTENV" => (1, 1),
        "FSTSW" | "FNSTSW" | "FXCH" => (0, 1),
        "FADD" | "FSUB" | "FSUBR" | "FMUL" | "FDIV" | "FDIVR" | "FCOM" | "FCOMP" => (1, 2),
        "FADDP" | "FSUBP" | "FSUBRP" | "FMULP" | "FDIVP" | "FDIVRP" | "FCOMIP" | "FUCOMIP" => {
            (0, 2)
        }
        _ if is_setcc(name) => (1, 1),
        _ => return None,
    };
    Some(range)
}

/// `SETNE al`, `SETB al`: the byte-setting forms of the same conditions the jumps test.
fn is_setcc(name: &str) -> bool {
    matches!(
        name,
        "SETE" | "SETNE" | "SETZ" | "SETNZ" | "SETL" | "SETLE" | "SETG" | "SETGE" | "SETB"
            | "SETBE" | "SETA" | "SETAE" | "SETC" | "SETNC" | "SETS" | "SETNS" | "SETO"
            | "SETNO" | "SETP" | "SETNP"
    )
}

/// Where a dotted name ends: `a.b.c` runs to the token after `c`. `from` is the index
/// of the first name, which is how `&name` and a bare `a.b` both find their end.
fn dotted_end(tokens: &[Token], from: usize) -> usize {
    let mut end = from + 1;
    while end + 1 < tokens.len() && tokens[end].kind == Kind::Dot && is_name(&tokens[end + 1]) {
        end += 2;
    }
    end
}

/// Whether a token reads as a name in an asm operand. The lexer turns a field called
/// `in` into a keyword, and the corpus's asm still writes it as a field, so asm names
/// are read by their text and not by their kind.
fn is_name(token: &Token) -> bool {
    let text = token.text.as_str();
    !text.is_empty()
        && text
            .chars()
            .next()
            .map(|c| c.is_alphabetic() || c == '_')
            .unwrap_or(false)
        && text.chars().all(|c| c.is_alphanumeric() || c == '_')
}

/// `<symbol>+<offset>` for a dotted name in an asm operand, or the offset alone when
/// the name started at a class name.
fn offset_text(base: &str, offset: i64) -> String {
    if base.is_empty() {
        format!("{}", offset)
    } else if offset == 0 {
        base.to_string()
    } else {
        format!("{}+{}", base, offset)
    }
}

fn symbol(name: &str) -> String {
    if is_register_name(name) || is_assembler_word(name) {
        format!("hc_{}", name)
    } else {
        name.to_string()
    }
}

/// Whether gas reads this name as one of its own words in Intel syntax. A function
/// called `Eq` produced `invalid use of operator "Eq"`: the symbol looked like the
/// assembler's own operator, and the same happened to `dx` before registers were
/// renamed. The prefix is applied to the definition and every use, so the link is
/// unaffected.
fn is_assembler_word(name: &str) -> bool {
    const WORDS: [&str; 46] = [
        "and", "or", "xor", "not", "mod", "shl", "shr", "sal", "sar", "eq", "ne", "lt", "le",
        "gt", "ge", "offset", "ptr", "byte", "word", "dword", "qword", "tbyte", "near", "far",
        "short", "flat", "seg", "cs", "ds", "es", "fs", "gs", "ss", "st", "mm", "cr", "dr",
        "tr", "int", "into", "rep", "lock", "call", "jmp", "mov", "lea",
    ];
    let lower = name.to_ascii_lowercase();
    WORDS.contains(&lower.as_str())
}

/// Whether gas reads this name as a register.
fn is_register_name(name: &str) -> bool {
    matches!(
        name,
        "rax" | "rbx" | "rcx" | "rdx" | "rsi" | "rdi" | "rbp" | "rsp" | "rip"
            | "eax" | "ebx" | "ecx" | "edx" | "esi" | "edi" | "ebp" | "esp" | "eip"
            | "ax" | "bx" | "cx" | "dx" | "si" | "di" | "bp" | "sp" | "ip"
            | "al" | "ah" | "bl" | "bh" | "cl" | "ch" | "dl" | "dh"
            | "sil" | "dil" | "bpl" | "spl"
    ) || name
        .strip_prefix('r')
        .and_then(|rest| rest.parse::<u8>().ok())
        .map(|n| (8..=15).contains(&n))
        .unwrap_or(false)
        || ["xmm", "ymm", "zmm"]
            .iter()
            .any(|p| name.strip_prefix(p).and_then(|n| n.parse::<u8>().ok()).is_some())
}

fn kind_name(stmt: &Stmt) -> &'static str {
    match stmt {
        Stmt::For { .. } => "for",
        Stmt::DoWhile { .. } => "do/while",
        Stmt::Switch { .. } => "switch",
        Stmt::Case(_) => "case",
        Stmt::CaseRange(_, _) => "a case range",
        Stmt::Default => "default",
        Stmt::Goto(_) => "goto",
        Stmt::Label(_, _) => "a label",
        Stmt::Asm(_) => "asm",
        Stmt::Directive { .. } => "a directive",
        _ => "this statement",
    }
}

/// A label may sit right before a `case`, which TempleOS does in its own source:
/// `start:` then `case 'π':`. The switch has to treat that pair as one arm, or the
/// case falls through to the general statement emitter and refuses.
/// What a HolyC conversion written as a call produces.
enum Conversion {
    /// An integer of this many bytes, so a narrow one can be masked.
    Int(usize),
    /// A double.
    Float,
}

/// `ToI64(x)` and its siblings: HolyC writes casts as calls.
fn conversion_width(name: &str) -> Option<Conversion> {
    Some(match name {
        "ToI64" | "ToU64" => Conversion::Int(8),
        "ToI32" | "ToU32" => Conversion::Int(4),
        "ToI16" | "ToU16" => Conversion::Int(2),
        "ToI8" | "ToU8" | "ToBool" => Conversion::Int(1),
        "ToF64" | "ToF32" => Conversion::Float,
        _ => return None,
    })
}

/// Whether this expression names storage: a variable, a field, an element or what a
/// pointer points at. Those can be loaded, and a class among them can be returned by
/// its words.
/// A memory operand: `[rax]`, `[rax+8]`, `[rbp-32]`.
fn operand(reg: &str, at: i64) -> String {
    if at == 0 {
        format!("[{}]", reg)
    } else {
        format!("[{}{:+}]", reg, at)
    }
}

fn is_addressable(expr: &Expr) -> bool {
    match expr {
        Expr::Ident(_) | Expr::Member { .. } | Expr::Index { .. } => true,
        Expr::Unary {
            op: UnOp::Deref, ..
        } => true,
        Expr::Cast { expr, .. } => is_addressable(expr),
        _ => false,
    }
}

/// The value of a `case` written as a number, when it is written as one. A bare
/// `case:` after a value the compiler cannot read is refused rather than guessed.
fn constant_case_value(expr: &Expr) -> Option<i64> {
    match expr {
        Expr::Int(v) => Some(*v as i64),
        Expr::Char(v) => Some(*v as i64),
        Expr::Bool(v) => Some(if *v { 1 } else { 0 }),
        Expr::Unary {
            op: UnOp::Neg,
            expr,
        } => constant_case_value(expr).map(|v| -v),
        _ => None,
    }
}

fn case_behind(stmt: &Stmt) -> Option<&Stmt> {
    match stmt {
        Stmt::Case(_) | Stmt::CaseAuto | Stmt::CaseRange(_, _) | Stmt::Default => Some(stmt),
        Stmt::Label(_, inner) => case_behind(inner),
        _ => None,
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

/// A short description of an expression, for the debugging switch only.
fn expr_shape(expr: &Expr) -> String {
    match expr {
        Expr::Ident(name) => format!("name {}", name),
        Expr::Member { name, .. } => format!("member .{}", name),
        Expr::Index { .. } => "index".to_string(),
        Expr::Call { callee, .. } => match &**callee {
            Expr::Ident(name) => format!("call {}", symbol(name)),
            _ => "call".to_string(),
        },
        Expr::Cast { ty, .. } => format!("cast to {}", ty.base),
        Expr::Unary { .. } => "unary".to_string(),
        other => expr_name(other).to_string(),
    }
}

/// The two segment-base builtins, as the register that holds them.
fn segment_register(name: &str) -> Option<&'static str> {
    match name {
        "Fs" => Some("fs"),
        "Gs" => Some("gs"),
        _ => None,
    }
}

/// `Fs` is `CTask *` and `Gs` is `CCPU *`, by the same rule TempleOS uses.
fn segment_builtin(name: &str) -> Option<Type> {
    let base = match name {
        "Fs" => "CTask",
        "Gs" => "CCPU",
        _ => return None,
    };
    Some(Type {
        base: base.to_string(),
        pointers: 1,
        array: None,
        more: Vec::new(),
        span: Span::default(),
    })
}
