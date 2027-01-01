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

    /// A frame slot for a class a call returns, so the callee has somewhere to write.
    fn mem_temp(&mut self, size: i64) -> i32 {
        self.mem_temps += 1;
        let name = format!("$mem{}", self.mem_temps);
        self.slot_sized(&name, size)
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
        // address: spill the words into a temporary this frame owns and take that.
        if let Expr::Call { .. } = expr {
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
        self.emit(program)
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

    /// The type a global name has in the file being compiled.
    fn global_type(&self, name: &str) -> Option<&Type> {
        let variants = self.globals.get(name)?;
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
            Expr::Ternary { then, .. } => self.expr_type(then),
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
                _ => None,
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
                self.expr(index);
                let _ = writeln!(self.out, "  mov rcx, {}", size);
                self.out
                    .push_str("  imul rax, rcx\n  pop rcx\n  add rax, rcx\n");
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
                                self.error(
                                    Span::default(),
                                    format!(
                                        "this initialiser is not data the backend can write: {}",
                                        why
                                    ),
                                );
                                return;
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
                        self.expr(init);
                        // A class of nine to sixteen bytes comes back in rax:rdx, and
                        // this path stored only rax: `S t=Make(40)` left the second
                        // half of `t` at zero, so `t.v[1]` read 0 where 2 was right.
                        if self.param_words(&ty) == 2 && self.value_is_float(init) != Some(true)
                        {
                            let _ = writeln!(self.out, "  mov [rbp{}], rax", off);
                            let _ = writeln!(self.out, "  mov [rbp{}], rdx", off + 8);
                        } else {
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
                        self.error(
                            Span::default(),
                            "returning a class from an expression that is not a variable is not supported yet",
                        );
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
                            self.expr(high);
                            self.out.push_str("  mov r9, rax\n  pop r8\n");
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
        }
        for &i in on_stack.iter().rev() {
            self.expr(&list[i]);
            self.out.push_str("  push rax\n");
        }
        for (i, arg) in list.iter().enumerate() {
            if dest[i].is_none() {
                continue;
            }
            self.expr(arg);
            self.out.push_str("  push rax\n");
        }
        for i in (0..list.len()).rev() {
            match &dest[i] {
                Some(reg) if reg.starts_with("xmm") => {
                    let _ = writeln!(self.out, "  pop rax\n  movq {}, rax", reg);
                }
                Some(reg) => {
                    let _ = writeln!(self.out, "  pop {}", reg);
                }
                None => {}
            }
        }
        let _ = writeln!(self.out, "  mov al, {}\n  call printf", floats);
        if !on_stack.is_empty() || pad == 1 {
            let _ = writeln!(self.out, "  add rsp, {}", 8 * (on_stack.len() + pad));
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
                    (true, false) => self
                        .out
                        .push_str("  movq xmm0, rax\n  cvttsd2si rax, xmm0\n"),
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
                        let size = self.size_of_ty(ty);
                        let unsigned = matches!(
                            ty.base.as_str(),
                            "U8" | "U16" | "U32" | "U64" | "Bool"
                        );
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
                        self.out.push_str("  movzx rax, byte ptr [rax]\n");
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
                        self.out.push_str("  movzx rax, byte ptr [rax]\n");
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
                    self.out.push_str("  movzx rax, byte ptr [rax]\n");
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
                let n = self.next_label();
                self.expr(cond);
                self.out.push_str("  test rax, rax\n");
                let _ = writeln!(self.out, "  je .Lelse{}", n);
                self.expr(then);
                let _ = writeln!(self.out, "  jmp .Lend{}", n);
                let _ = writeln!(self.out, ".Lelse{}:", n);
                self.expr(otherwise);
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
                    match op {
                        BinOp::Add => self.out.push_str("  addsd xmm0, xmm1\n"),
                        BinOp::Sub => self.out.push_str("  subsd xmm0, xmm1\n"),
                        BinOp::Mul => self.out.push_str("  mulsd xmm0, xmm1\n"),
                        BinOp::Div => self.out.push_str("  divsd xmm0, xmm1\n"),
                        BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge | BinOp::Eq | BinOp::Ne => {
                            self.out.push_str("  ucomisd xmm0, xmm1\n");
                            let set = match op {
                                BinOp::Lt => "setb",
                                BinOp::Le => "setbe",
                                BinOp::Gt => "seta",
                                BinOp::Ge => "setae",
                                BinOp::Eq => "sete",
                                _ => "setne",
                            };
                            let _ = writeln!(self.out, "  {} al\n  movzx rax, al", set);
                            return;
                        }
                        // `x % y` on floats is a remainder: x - trunc(x/y)*y. TempleOS
                        // writes `π%(2*π)` and means it, so this is real arithmetic
                        // and not the bit pattern.
                        BinOp::Rem => {
                            self.out.push_str(
                                "  movapd xmm2, xmm0\n  divsd xmm2, xmm1\n  cvttsd2si rax, xmm2\n  cvtsi2sd xmm2, rax\n  mulsd xmm2, xmm1\n  subsd xmm0, xmm2\n",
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
                        // `2.0**10` is a real power: the arguments are already in
                        // xmm0 and xmm1, which is where libm's pow takes them, and
                        // it returns in xmm0 as well.
                        BinOp::Pow => {
                            self.out.push_str(".extern pow\n  call pow\n");
                        }
                        // Every operator is handled above; the compiler checks that
                        // when the enum grows, which is why there is no catch-all.
                    }
                    self.out.push_str("  movq rax, xmm0\n");
                    return;
                }
                self.expr(lhs);
                self.out.push_str("  push rax\n");
                self.expr(rhs);
                self.out.push_str("  mov rcx, rax\n  pop rax\n");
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
                    BinOp::Pow => self.error(
                        Span::default(),
                        "the power operator is not supported by the backend yet",
                    ),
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
                            "  movapd xmm2, xmm0\n  divsd xmm2, xmm1\n  cvttsd2si rax, xmm2\n  cvtsi2sd xmm2, rax\n  mulsd xmm2, xmm1\n  subsd xmm0, xmm2\n",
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
                        self.out.push_str("  movzx rax, byte ptr [rax]\n");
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
                            Expr::Ident(_) | Expr::Member { .. } | Expr::Index { .. } => {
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
                    self.expr(callee);
                    let _ = writeln!(self.out, "  mov [rbp{}], rax", slot);
                    let pad = (stack_words + self.stack_extra) % 2;
                    if pad == 1 {
                        self.out.push_str("  sub rsp, 8\n");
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
                            }
                        } else if words[i] == 2 {
                            self.lvalue_from = "indirect-stack";
                            if !self.lvalue_addr(arg) {
                                return;
                            }
                            self.out.push_str("  push qword ptr [rax+8]\n");
                            self.out.push_str("  push qword ptr [rax]\n");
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
                        } else if sse_narrow[i] {
                            self.expr(arg);
                            self.out.push_str(
                                "  movq xmm15, rax\n  cvtsd2ss xmm15, xmm15\n  movd eax, xmm15\n  push rax\n",
                            );
                        } else {
                            self.expr(arg);
                            self.out.push_str("  push rax\n");
                        }
                    }
                    // The hidden pointer goes in first so that it lands in rdi when
                    // the registers are popped; every argument shifts one along.
                    if let Some(off) = ret_slot {
                        let _ = writeln!(self.out, "  lea rax, [rbp{}]\n  push rax", off);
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
                            } else {
                                // The value is already in rax:rdx, as in a direct call.
                                self.expr(arg);
                                self.out.push_str("  push rax\n  push rdx\n");
                            }
                        } else {
                            self.expr(arg);
                            self.out.push_str("  push rax\n");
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
                        Expr::Ident(_) | Expr::Member { .. } | Expr::Index { .. } => {
                            let ty = self.expr_type(arg);
                            ty.map(|t| self.param_words(&t)).unwrap_or(1)
                        }
                        // A call that returns a class of nine to sixteen bytes hands
                        // its value back in two registers, and passing that result
                        // straight to another call has to hand over both: `take(mk(7))`
                        // sent one word and the callee read the rest out of whatever
                        // rsi happened to hold, which is a silent wrong answer.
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
                for (i, count) in words.iter().enumerate() {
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
                        }
                    } else if words[i] == 2 {
                        if is_addressable(arg) {
                            self.lvalue_from = "call-stack";
                            if !self.lvalue_addr(arg) {
                                return;
                            }
                            self.out.push_str("  push qword ptr [rax+8]\n");
                            self.out.push_str("  push qword ptr [rax]\n");
                        } else {
                            // A class of nine to sixteen bytes that comes back from a
                            // call has no address of its own; it is in rax:rdx. With
                            // the six integer registers already spent, the class goes
                            // on the stack like any other, second word first so the
                            // first lands at the lower address.
                            self.expr(arg);
                            self.out.push_str("  push rdx\n  push rax\n");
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
                    } else {
                        self.expr(arg);
                        self.out.push_str("  push rax\n");
                    }
                }
                // The hidden return pointer is pushed before the register arguments,
                // so it is popped last and lands in rdi.
                let ret_slot = ret_mem.map(|size| self.mem_temp(size));
                if let Some(off) = ret_slot {
                    let _ = writeln!(self.out, "  lea rax, [rbp{}]\n  push rax", off);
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
                        } else {
                            // The value is already in rax:rdx - a call that returns a
                            // class of nine to sixteen bytes leaves it there. Both
                            // words go on the stack, the first one deeper, so the
                            // pops hand them to the registers in order.
                            self.expr(arg);
                            self.out.push_str("  push rax\n  push rdx\n");
                        }
                    } else {
                        self.expr(arg);
                        self.out.push_str("  push rax\n");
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
                if stack_words > 0 || pad == 1 {
                    let _ = writeln!(self.out, "  add rsp, {}", 8 * (stack_words + pad));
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
