use std::collections::{HashMap, HashSet};

use crate::ast::{CaseArm, Expr, Pattern, Stmt, Visibility};
use crate::lexer::LiteralVal;

#[derive(Debug, Clone)]
pub struct ClassBuildSpec {
    pub name: String,
    pub superclass: Option<String>,
    pub interfaces: Vec<String>,
    pub is_abstract: bool,
    pub static_fields: Vec<(String, bool, Visibility)>,   // (name, is_const, vis)
    pub instance_fields: Vec<(String, bool, Visibility)>, // (name, is_const, vis)
    pub methods: Vec<(String, usize, bool, Visibility)>,  // (name, code_idx, is_static, vis)
}

#[derive(Debug, Clone)]
pub enum Op {
    LoadConst(usize),
    LoadGlobal(String),
    StoreGlobal(String),
    LoadLocal(usize),
    StoreLocal(usize),
    LoadDeref(String),
    StoreDeref(String),
    Pop,
    Dup,
    Add,
    Sub,
    Mul,
    Div,
    Mod,
    Negate,
    Eq,
    Neq,
    Lt,
    Lte,
    Gt,
    Gte,
    Not,
    Jump(usize),
    JumpIfFalse(usize),
    JumpIfFalseOrPop(usize),
    JumpIfTrueOrPop(usize),
    JumpIfNone(usize),
    BuildList(usize),
    BuildTuple(usize),
    BuildDict(usize),
    BuildSet(usize),
    BuildArray,
    LoadSubscript,
    StoreSubscript,
    LoadAttr(String),
    StoreAttr(String),
    MakeFunction(usize), // const idx to Code
    Call(usize),
    Return,
    Print,
    Throw,
    SetupTry(usize, usize), // catch_ip, catch_slot
    PopTry,
    ForCheck(usize, usize, usize, usize), // cur, end, step, exit_ip
    ForStep(usize, usize),                // cur, step
    MatchPattern(usize),                  // const idx to Pattern
    CheckType(String, String),            // type_name, context
    BuildClass(ClassBuildSpec),
    LoadSuper(String, String), // superclass_name, method_name
    IncLocal(usize),           // in-place i = i + 1
    Import(String),            // import "path.vyom"
    Line(usize),               // source line marker for debugger
}

#[derive(Debug, Clone)]
pub enum ConstVal {
    Null,
    Bool(bool),
    Int(i64),
    Float(f64),
    Str(String),
    Code(Code),
    Pattern(Pattern),
}

#[derive(Debug, Clone)]
pub struct Code {
    pub name: String,
    pub instructions: Vec<Op>,
    pub consts: Vec<ConstVal>,
    pub nlocals: usize,
    pub argcount: usize,
    pub cell_vars: HashSet<String>,
    pub free_vars: HashSet<String>,
    pub param_cells: HashMap<usize, String>,
    pub local_names: HashMap<usize, String>,
}

fn collect_pattern_vars(pattern: &Pattern, out: &mut Vec<String>) {
    match pattern {
        Pattern::Variable(name) => {
            if !out.contains(name) {
                out.push(name.clone());
            }
        }
        Pattern::List(elems) | Pattern::Tuple(elems) => {
            for e in elems {
                collect_pattern_vars(e, out);
            }
        }
        Pattern::Dict(entries) => {
            for (_, e) in entries {
                collect_pattern_vars(e, out);
            }
        }
        Pattern::Or(subs) => {
            for s in subs {
                collect_pattern_vars(s, out);
            }
        }
        _ => {}
    }
}

fn collect_names_expr(expr: &Expr, out: &mut HashSet<String>) {
    match expr {
        Expr::Variable(n) => {
            out.insert(n.clone());
        }
        Expr::Binary { left, right, .. } => {
            collect_names_expr(left, out);
            collect_names_expr(right, out);
        }
        Expr::Unary { operand, .. } | Expr::Grouping(operand) | Expr::ArrayLiteral(operand) => {
            collect_names_expr(operand, out);
        }
        Expr::ListLiteral(es) | Expr::TupleLiteral(es) | Expr::SetLiteral(es) => {
            for e in es {
                collect_names_expr(e, out);
            }
        }
        Expr::DictLiteral(entries) => {
            for (k, v) in entries {
                collect_names_expr(k, out);
                collect_names_expr(v, out);
            }
        }
        Expr::Subscript { base, index } => {
            collect_names_expr(base, out);
            collect_names_expr(index, out);
        }
        Expr::Call { callee, arguments } => {
            collect_names_expr(callee, out);
            for a in arguments {
                collect_names_expr(a, out);
            }
        }
        Expr::Member { base, .. } => collect_names_expr(base, out),
        Expr::Assign { target, value } => {
            collect_names_expr(target, out);
            collect_names_expr(value, out);
        }
        Expr::FunctionExpr { body, .. } => collect_names_stmts(body, out),
        Expr::MatchExpr { value, arms } => {
            collect_names_expr(value, out);
            for a in arms {
                if let Some(g) = &a.guard {
                    collect_names_expr(g, out);
                }
                collect_names_stmts(&a.body, out);
            }
        }
        Expr::IsPattern { expr, .. } => collect_names_expr(expr, out),
        Expr::SuperMember { .. } => {
            out.insert("this".to_string());
        }
        Expr::Literal(_, _) => {}
    }
}

fn collect_names_stmts(stmts: &[Stmt], out: &mut HashSet<String>) {
    for s in stmts {
        match s {
            Stmt::ExprStmt(e) | Stmt::PrintStmt(e) | Stmt::ThrowStmt(e) => {
                collect_names_expr(e, out)
            }
            Stmt::LetStmt { initializer, .. } => {
                if let Some(e) = initializer {
                    collect_names_expr(e, out);
                }
            }
            Stmt::BlockStmt(b) | Stmt::LoopStmt(b) => collect_names_stmts(b, out),
            Stmt::IfStmt {
                condition,
                then_branch,
                else_branch,
            } => {
                collect_names_expr(condition, out);
                collect_names_stmts(std::slice::from_ref(then_branch), out);
                if let Some(eb) = else_branch {
                    collect_names_stmts(std::slice::from_ref(eb), out);
                }
            }
            Stmt::WhileStmt { condition, body } => {
                collect_names_expr(condition, out);
                collect_names_stmts(std::slice::from_ref(body), out);
            }
            Stmt::ForStmt {
                start,
                end,
                step,
                body,
                ..
            } => {
                collect_names_expr(start, out);
                collect_names_expr(end, out);
                if let Some(st) = step {
                    collect_names_expr(st, out);
                }
                collect_names_stmts(body, out);
            }
            Stmt::ReturnStmt(Some(e)) => collect_names_expr(e, out),
            Stmt::TryCatchStmt {
                try_block,
                catch_block,
                ..
            } => {
                collect_names_stmts(try_block, out);
                collect_names_stmts(catch_block, out);
            }
            Stmt::FunctionStmt { body, .. } => collect_names_stmts(body, out),
            Stmt::MatchStmt { value, arms } => {
                collect_names_expr(value, out);
                for a in arms {
                    if let Some(g) = &a.guard {
                        collect_names_expr(g, out);
                    }
                    collect_names_stmts(&a.body, out);
                }
            }
            Stmt::ClassStmt { methods, .. } => {
                for m in methods {
                    collect_names_stmts(&m.body, out);
                }
            }
            Stmt::BreakStmt | Stmt::ReturnStmt(None) | Stmt::InterfaceStmt { .. } | Stmt::ImportStmt(_) | Stmt::Line(_) => {}
        }
    }
}

fn collect_nested_refs(stmts: &[Stmt], out: &mut HashSet<String>) {
    fn walk_expr(expr: &Expr, out: &mut HashSet<String>) {
        match expr {
            Expr::FunctionExpr { body, .. } => collect_names_stmts(body, out),
            Expr::Binary { left, right, .. } => {
                walk_expr(left, out);
                walk_expr(right, out);
            }
            Expr::Unary { operand, .. } | Expr::Grouping(operand) | Expr::ArrayLiteral(operand) => {
                walk_expr(operand, out);
            }
            Expr::ListLiteral(es) | Expr::TupleLiteral(es) | Expr::SetLiteral(es) => {
                for e in es {
                    walk_expr(e, out);
                }
            }
            Expr::DictLiteral(entries) => {
                for (k, v) in entries {
                    walk_expr(k, out);
                    walk_expr(v, out);
                }
            }
            Expr::Subscript { base, index } => {
                walk_expr(base, out);
                walk_expr(index, out);
            }
            Expr::Call { callee, arguments } => {
                walk_expr(callee, out);
                for a in arguments {
                    walk_expr(a, out);
                }
            }
            Expr::Member { base, .. } => walk_expr(base, out),
            Expr::Assign { target, value } => {
                walk_expr(target, out);
                walk_expr(value, out);
            }
            Expr::MatchExpr { value, arms } => {
                walk_expr(value, out);
                for a in arms {
                    if let Some(g) = &a.guard {
                        walk_expr(g, out);
                    }
                    collect_nested_refs(&a.body, out);
                }
            }
            Expr::IsPattern { expr, .. } => walk_expr(expr, out),
            Expr::SuperMember { .. } => {
                out.insert("this".to_string());
            }
            Expr::Literal(_, _) | Expr::Variable(_) => {}
        }
    }

    for s in stmts {
        match s {
            Stmt::FunctionStmt { body, .. } => collect_names_stmts(body, out),
            Stmt::ExprStmt(e) | Stmt::PrintStmt(e) | Stmt::ThrowStmt(e) => walk_expr(e, out),
            Stmt::LetStmt {
                initializer: Some(e),
                ..
            } => walk_expr(e, out),
            Stmt::BlockStmt(b) | Stmt::LoopStmt(b) => collect_nested_refs(b, out),
            Stmt::IfStmt {
                condition,
                then_branch,
                else_branch,
            } => {
                walk_expr(condition, out);
                collect_nested_refs(std::slice::from_ref(then_branch), out);
                if let Some(eb) = else_branch {
                    collect_nested_refs(std::slice::from_ref(eb), out);
                }
            }
            Stmt::WhileStmt { condition, body } => {
                walk_expr(condition, out);
                collect_nested_refs(std::slice::from_ref(body), out);
            }
            Stmt::ForStmt {
                start,
                end,
                step,
                body,
                ..
            } => {
                walk_expr(start, out);
                walk_expr(end, out);
                if let Some(st) = step {
                    walk_expr(st, out);
                }
                collect_nested_refs(body, out);
            }
            Stmt::ReturnStmt(Some(e)) => walk_expr(e, out),
            Stmt::TryCatchStmt {
                try_block,
                catch_block,
                ..
            } => {
                collect_nested_refs(try_block, out);
                collect_nested_refs(catch_block, out);
            }
            Stmt::MatchStmt { value, arms } => {
                walk_expr(value, out);
                for a in arms {
                    if let Some(g) = &a.guard {
                        walk_expr(g, out);
                    }
                    collect_nested_refs(&a.body, out);
                }
            }
            Stmt::ClassStmt { methods, .. } => {
                for m in methods {
                    collect_names_stmts(&m.body, out);
                }
            }
            _ => {}
        }
    }
}

/// AST-level constant folding for numeric literals.
fn fold_expr(expr: &Expr) -> Option<ConstVal> {
    match expr {
        Expr::Literal(LiteralVal::Int(i), None) => Some(ConstVal::Int(*i)),
        Expr::Literal(LiteralVal::Float(f), None) => Some(ConstVal::Float(*f)),
        Expr::Grouping(inner) => fold_expr(inner),
        Expr::Unary { op, operand } if op == "-" => match fold_expr(operand)? {
            ConstVal::Int(i) => i.checked_neg().map(ConstVal::Int),
            ConstVal::Float(f) => Some(ConstVal::Float(-f)),
            _ => None,
        },
        Expr::Binary { left, op, right } => {
            let l = fold_expr(left)?;
            let r = fold_expr(right)?;
            match (l, r, op.as_str()) {
                (ConstVal::Int(a), ConstVal::Int(b), "+") => a.checked_add(b).map(ConstVal::Int),
                (ConstVal::Int(a), ConstVal::Int(b), "-") => a.checked_sub(b).map(ConstVal::Int),
                (ConstVal::Int(a), ConstVal::Int(b), "*") => a.checked_mul(b).map(ConstVal::Int),
                (ConstVal::Int(a), ConstVal::Int(b), "%") if b != 0 => {
                    a.checked_rem(b).map(ConstVal::Int)
                }
                (ConstVal::Int(a), ConstVal::Int(b), "/") if b != 0 => {
                    Some(ConstVal::Float((a as f64) / (b as f64)))
                }
                (ConstVal::Float(a), ConstVal::Float(b), "+") => Some(ConstVal::Float(a + b)),
                (ConstVal::Float(a), ConstVal::Float(b), "-") => Some(ConstVal::Float(a - b)),
                (ConstVal::Float(a), ConstVal::Float(b), "*") => Some(ConstVal::Float(a * b)),
                (ConstVal::Float(a), ConstVal::Float(b), "/") if b != 0.0 => {
                    Some(ConstVal::Float(a / b))
                }
                _ => None,
            }
        }
        _ => None,
    }
}

pub struct Compiler<'a> {
    parent: Option<&'a mut Compiler<'a>>,
    is_module: bool,
    instructions: Vec<Op>,
    consts: Vec<ConstVal>,
    locals: HashMap<String, usize>,
    next_local: usize,
    argcount: usize,
    name: String,
    loop_breaks: Vec<Vec<usize>>,
    try_depth: usize,
    loop_try_depths: Vec<usize>,
    cell_vars: HashSet<String>,
    free_vars: HashSet<String>,
    nested_refs: HashSet<String>,
    param_cells: HashMap<usize, String>,
    const_vars: HashSet<String>,
    var_types: HashMap<String, String>,
    return_type: Option<String>,
    current_superclass: Option<String>,
}

impl<'a> Compiler<'a> {
    pub fn compile_module(stmts: &[Stmt], name: &str) -> Result<Code, String> {
        let mut c = Compiler {
            parent: None,
            is_module: true,
            instructions: Vec::new(),
            consts: Vec::new(),
            locals: HashMap::new(),
            next_local: 0,
            argcount: 0,
            name: name.to_string(),
            loop_breaks: Vec::new(),
            try_depth: 0,
            loop_try_depths: Vec::new(),
            cell_vars: HashSet::new(),
            free_vars: HashSet::new(),
            nested_refs: HashSet::new(),
            param_cells: HashMap::new(),
            const_vars: HashSet::new(),
            var_types: HashMap::new(),
            return_type: None,
            current_superclass: None,
        };
        collect_nested_refs(stmts, &mut c.nested_refs);
        for s in stmts {
            c.compile_stmt(s)?;
        }
        let null_idx = c.add_const(ConstVal::Null);
        c.emit(Op::LoadConst(null_idx));
        c.emit(Op::Return);

        Ok(Code {
            name: c.name,
            instructions: c.instructions,
            consts: c.consts,
            nlocals: c.next_local,
            argcount: 0,
            cell_vars: c.cell_vars,
            free_vars: c.free_vars,
            param_cells: c.param_cells,
            local_names: c.locals.into_iter().map(|(k, v)| (v, k)).collect(),
        })
    }

    fn add_const(&mut self, v: ConstVal) -> usize {
        self.consts.push(v);
        self.consts.len() - 1
    }

    fn emit(&mut self, op: Op) {
        self.instructions.push(op);
    }

    fn new_temp(&mut self) -> usize {
        let idx = self.next_local;
        self.next_local += 1;
        idx
    }

    fn alloc_local(&mut self, name: &str) -> usize {
        if let Some(&idx) = self.locals.get(name) {
            idx
        } else {
            let idx = self.next_local;
            self.locals.insert(name.to_string(), idx);
            self.next_local += 1;
            idx
        }
    }

    fn is_const_var(&self, name: &str) -> bool {
        if self.const_vars.contains(name) {
            return true;
        }
        if self.locals.contains_key(name) || self.cell_vars.contains(name) {
            return false;
        }
        let mut cur = self.parent.as_deref();
        while let Some(p) = cur {
            if p.const_vars.contains(name) {
                return true;
            }
            if p.locals.contains_key(name) || p.cell_vars.contains(name) {
                return false;
            }
            cur = p.parent.as_deref();
        }
        false
    }

    fn is_captured_in_ancestor(&mut self, name: &str) -> bool {
        let mut cur = self.parent.as_deref_mut();
        while let Some(p) = cur {
            if p.cell_vars.contains(name) || p.locals.contains_key(name) {
                p.cell_vars.insert(name.to_string());
                return true;
            }
            cur = p.parent.as_deref_mut();
        }
        false
    }

    fn emit_load_var(&mut self, name: &str) {
        if self.cell_vars.contains(name) || self.free_vars.contains(name) {
            self.emit(Op::LoadDeref(name.to_string()));
        } else if let Some(&idx) = self.locals.get(name) {
            self.emit(Op::LoadLocal(idx));
        } else if self.is_captured_in_ancestor(name) {
            self.free_vars.insert(name.to_string());
            self.emit(Op::LoadDeref(name.to_string()));
        } else {
            self.emit(Op::LoadGlobal(name.to_string()));
        }
    }

    fn emit_store_var(&mut self, name: &str) {
        if self.cell_vars.contains(name) || self.free_vars.contains(name) {
            self.emit(Op::StoreDeref(name.to_string()));
        } else if let Some(&idx) = self.locals.get(name) {
            self.emit(Op::StoreLocal(idx));
        } else if self.is_captured_in_ancestor(name) {
            self.free_vars.insert(name.to_string());
            self.emit(Op::StoreDeref(name.to_string()));
        } else {
            self.emit(Op::StoreGlobal(name.to_string()));
        }
    }

    fn patch_jump(&mut self, idx: usize, target: usize) {
        match &mut self.instructions[idx] {
            Op::Jump(t)
            | Op::JumpIfFalse(t)
            | Op::JumpIfFalseOrPop(t)
            | Op::JumpIfTrueOrPop(t)
            | Op::JumpIfNone(t)
            | Op::ForCheck(_, _, _, t)
            | Op::SetupTry(t, _) => *t = target,
            _ => {}
        }
    }

    fn compile_function(
        &mut self,
        name: &str,
        params: &[String],
        param_types: &HashMap<String, String>,
        return_type: Option<&String>,
        body: &[Stmt],
    ) -> Result<Code, String> {
        // SAFETY: We reborrow `self` with a shorter lifetime inside `sub` and drop `sub` before returning.
        let self_ptr: *mut Compiler<'a> = self;
        let parent_ref: &mut Compiler<'_> = unsafe { &mut *self_ptr };
        let mut sub = Compiler {
            parent: Some(unsafe { std::mem::transmute::<&mut Compiler<'_>, &mut Compiler<'_>>(parent_ref) }),
            is_module: false,
            instructions: Vec::new(),
            consts: Vec::new(),
            locals: HashMap::new(),
            next_local: 0,
            argcount: params.len(),
            name: name.to_string(),
            loop_breaks: Vec::new(),
            try_depth: 0,
            loop_try_depths: Vec::new(),
            cell_vars: HashSet::new(),
            free_vars: HashSet::new(),
            nested_refs: HashSet::new(),
            param_cells: HashMap::new(),
            const_vars: HashSet::new(),
            var_types: HashMap::new(),
            return_type: return_type.cloned(),
            current_superclass: self.current_superclass.clone(),
        };
        collect_nested_refs(body, &mut sub.nested_refs);
        for (i, p) in params.iter().enumerate() {
            if sub.nested_refs.contains(p) {
                sub.cell_vars.insert(p.clone());
                sub.param_cells.insert(i, p.clone());
            } else {
                let idx = sub.next_local;
                sub.locals.insert(p.clone(), idx);
                sub.next_local += 1;
            }
        }
        for (p, t) in param_types {
            sub.var_types.insert(p.clone(), t.clone());
            sub.emit_load_var(p);
            sub.emit(Op::CheckType(t.clone(), format!("parameter '{}'", p)));
            sub.emit(Op::Pop);
        }
        for s in body {
            sub.compile_stmt(s)?;
        }
        let null_idx = sub.add_const(ConstVal::Null);
        sub.emit(Op::LoadConst(null_idx));
        if let Some(rt) = &sub.return_type {
            sub.emit(Op::CheckType(rt.clone(), "return value".to_string()));
        }
        sub.emit(Op::Return);

        Ok(Code {
            name: sub.name,
            instructions: sub.instructions,
            consts: sub.consts,
            nlocals: sub.next_local,
            argcount: sub.argcount,
            cell_vars: sub.cell_vars,
            free_vars: sub.free_vars,
            param_cells: sub.param_cells,
            local_names: sub.locals.into_iter().map(|(k, v)| (v, k)).collect(),
        })
    }

    fn compile_stmt(&mut self, stmt: &Stmt) -> Result<(), String> {
        match stmt {
            Stmt::BlockStmt(stmts) => {
                let saved_locals = self.locals.clone();
                let saved_consts = self.const_vars.clone();
                let saved_types = self.var_types.clone();
                for s in stmts {
                    self.compile_stmt(s)?;
                }
                self.locals = saved_locals;
                self.const_vars = saved_consts;
                self.var_types = saved_types;
            }
            Stmt::LetStmt { name, initializer, is_const, type_ann } => {
                if *is_const {
                    self.const_vars.insert(name.clone());
                }
                if let Some(init) = initializer {
                    self.compile_expr(init)?;
                } else {
                    let null_idx = self.add_const(ConstVal::Null);
                    self.emit(Op::LoadConst(null_idx));
                }
                if let Some(t) = type_ann {
                    self.var_types.insert(name.clone(), t.clone());
                    self.emit(Op::CheckType(t.clone(), format!("'{}'", name)));
                }
                if self.is_module {
                    self.emit(Op::StoreGlobal(name.clone()));
                } else if self.nested_refs.contains(name) || self.cell_vars.contains(name) {
                    self.cell_vars.insert(name.clone());
                    self.emit(Op::StoreDeref(name.clone()));
                } else {
                    let idx = self.next_local;
                    self.next_local += 1;
                    self.locals.insert(name.clone(), idx);
                    self.emit(Op::StoreLocal(idx));
                }
            }
            Stmt::PrintStmt(e) => {
                self.compile_expr(e)?;
                self.emit(Op::Print);
            }
            Stmt::ExprStmt(e) => {
                self.compile_expr(e)?;
                if matches!(self.instructions.last(), Some(Op::LoadLocal(_)))
                    && self.instructions.len() >= 2
                    && matches!(self.instructions[self.instructions.len() - 2], Op::IncLocal(_))
                {
                    self.instructions.pop();
                } else {
                    self.emit(Op::Pop);
                }
            }
            Stmt::IfStmt {
                condition,
                then_branch,
                else_branch,
            } => {
                self.compile_expr(condition)?;
                let jf = self.instructions.len();
                self.emit(Op::JumpIfFalse(0));
                self.compile_stmt(then_branch)?;
                let jend = self.instructions.len();
                self.emit(Op::Jump(0));
                self.patch_jump(jf, self.instructions.len());
                if let Some(eb) = else_branch {
                    self.compile_stmt(eb)?;
                }
                self.patch_jump(jend, self.instructions.len());
            }
            Stmt::WhileStmt { condition, body } => {
                let start = self.instructions.len();
                self.compile_expr(condition)?;
                let jf = self.instructions.len();
                self.emit(Op::JumpIfFalse(0));
                self.loop_breaks.push(Vec::new());
                self.loop_try_depths.push(self.try_depth);
                self.compile_stmt(body)?;
                self.emit(Op::Jump(start));
                let end = self.instructions.len();
                self.patch_jump(jf, end);
                self.loop_try_depths.pop();
                if let Some(breaks) = self.loop_breaks.pop() {
                    for b in breaks {
                        self.patch_jump(b, end);
                    }
                }
            }
            Stmt::ForStmt {
                name,
                start,
                end,
                step,
                body,
            } => {
                let saved_locals = self.locals.clone();
                let cur_idx = self.alloc_local(name);
                let end_idx = self.new_temp();
                let step_idx = self.new_temp();

                self.compile_expr(start)?;
                self.emit(Op::StoreLocal(cur_idx));
                self.compile_expr(end)?;
                self.emit(Op::StoreLocal(end_idx));
                if let Some(st) = step {
                    self.compile_expr(st)?;
                } else {
                    let one = self.add_const(ConstVal::Int(1));
                    self.emit(Op::LoadConst(one));
                }
                self.emit(Op::StoreLocal(step_idx));

                let loop_start = self.instructions.len();
                let j_exit = self.instructions.len();
                self.emit(Op::ForCheck(cur_idx, end_idx, step_idx, 0));

                self.loop_breaks.push(Vec::new());
                self.loop_try_depths.push(self.try_depth);
                if !self.is_module && self.nested_refs.contains(name) {
                    self.cell_vars.insert(name.clone());
                    self.emit(Op::LoadLocal(cur_idx));
                    self.emit(Op::StoreDeref(name.clone()));
                }
                for s in body {
                    self.compile_stmt(s)?;
                }
                self.emit(Op::ForStep(cur_idx, step_idx));
                self.emit(Op::Jump(loop_start));

                let exit_pos = self.instructions.len();
                self.patch_jump(j_exit, exit_pos);
                self.loop_try_depths.pop();
                if let Some(breaks) = self.loop_breaks.pop() {
                    for b in breaks {
                        self.patch_jump(b, exit_pos);
                    }
                }
                self.locals = saved_locals;
            }
            Stmt::LoopStmt(body) => {
                let start = self.instructions.len();
                self.loop_breaks.push(Vec::new());
                self.loop_try_depths.push(self.try_depth);
                for s in body {
                    self.compile_stmt(s)?;
                }
                self.emit(Op::Jump(start));
                let end = self.instructions.len();
                self.loop_try_depths.pop();
                if let Some(breaks) = self.loop_breaks.pop() {
                    for b in breaks {
                        self.patch_jump(b, end);
                    }
                }
            }
            Stmt::Line(ln) => {
                self.emit(Op::Line(*ln));
            }
            Stmt::BreakStmt => {
                if self.loop_breaks.is_empty() {
                    return Err("'break' used outside of a loop".to_string());
                }
                let loop_try_depth = self.loop_try_depths.last().copied().unwrap_or(0);
                for _ in loop_try_depth..self.try_depth {
                    self.emit(Op::PopTry);
                }
                let j = self.instructions.len();
                self.emit(Op::Jump(0));
                if let Some(top) = self.loop_breaks.last_mut() {
                    top.push(j);
                }
            }
            Stmt::FunctionStmt { name, params, param_types, return_type, body } => {
                let code = self.compile_function(name, params, param_types, return_type.as_ref(), body)?;
                let idx = self.add_const(ConstVal::Code(code));
                self.emit(Op::MakeFunction(idx));
                if self.is_module {
                    self.emit(Op::StoreGlobal(name.clone()));
                } else if self.nested_refs.contains(name) || self.cell_vars.contains(name) {
                    self.cell_vars.insert(name.clone());
                    self.emit(Op::StoreDeref(name.clone()));
                } else {
                    let lidx = self.alloc_local(name);
                    self.emit(Op::StoreLocal(lidx));
                }
            }
            Stmt::ReturnStmt(val) => {
                if let Some(v) = val {
                    self.compile_expr(v)?;
                } else {
                    let null_idx = self.add_const(ConstVal::Null);
                    self.emit(Op::LoadConst(null_idx));
                }
                if let Some(rt) = &self.return_type {
                    self.emit(Op::CheckType(rt.clone(), "return value".to_string()));
                }
                self.emit(Op::Return);
            }
            Stmt::ThrowStmt(e) => {
                self.compile_expr(e)?;
                self.emit(Op::Throw);
            }
            Stmt::TryCatchStmt {
                try_block,
                catch_name,
                catch_block,
            } => {
                let saved_locals = self.locals.clone();
                let catch_slot = self.alloc_local(catch_name);
                let setup_pos = self.instructions.len();
                self.emit(Op::SetupTry(0, catch_slot));
                self.try_depth += 1;
                for s in try_block {
                    self.compile_stmt(s)?;
                }
                self.try_depth -= 1;
                self.emit(Op::PopTry);
                let j_end = self.instructions.len();
                self.emit(Op::Jump(0));

                let catch_start = self.instructions.len();
                self.patch_jump(setup_pos, catch_start);
                if !self.is_module && self.nested_refs.contains(catch_name) {
                    self.cell_vars.insert(catch_name.clone());
                    self.emit(Op::LoadLocal(catch_slot));
                    self.emit(Op::StoreDeref(catch_name.clone()));
                }
                for s in catch_block {
                    self.compile_stmt(s)?;
                }
                self.locals = saved_locals;
                self.patch_jump(j_end, self.instructions.len());
            }
            Stmt::MatchStmt { value, arms } => {
                self.compile_match(value, arms, false)?;
            }
            Stmt::InterfaceStmt { .. } => {}
            Stmt::ImportStmt(path) => {
                self.emit(Op::Import(path.clone()));
            }
            Stmt::ClassStmt {
                name,
                superclass,
                interfaces,
                is_abstract,
                static_fields,
                instance_fields,
                methods,
            } => {
                // Push static field initializers onto the stack in order
                let mut static_specs = Vec::new();
                for f in static_fields {
                    if let Some(init) = &f.initializer {
                        self.compile_expr(init)?;
                    } else {
                        let nidx = self.add_const(ConstVal::Null);
                        self.emit(Op::LoadConst(nidx));
                    }
                    static_specs.push((f.name.clone(), f.is_const, f.visibility));
                }

                // Push instance field default initializers onto the stack in order
                let mut instance_specs = Vec::new();
                for f in instance_fields {
                    if let Some(init) = &f.initializer {
                        self.compile_expr(init)?;
                    } else {
                        let nidx = self.add_const(ConstVal::Null);
                        self.emit(Op::LoadConst(nidx));
                    }
                    instance_specs.push((f.name.clone(), f.is_const, f.visibility));
                }

                let prev_sup = self.current_superclass.clone();
                self.current_superclass = superclass.clone();
                let mut compiled_methods = Vec::new();
                for m in methods {
                    if m.is_abstract {
                        continue;
                    }
                    let mut m_params = Vec::with_capacity(m.params.len() + 1);
                    if !m.is_static {
                        m_params.push("this".to_string());
                    }
                    m_params.extend(m.params.iter().cloned());
                    let code = self.compile_function(
                        &format!("{}.{}", name, m.name),
                        &m_params,
                        &m.param_types,
                        m.return_type.as_ref(),
                        &m.body,
                    )?;
                    let cidx = self.add_const(ConstVal::Code(code));
                    compiled_methods.push((m.name.clone(), cidx, m.is_static, m.visibility));
                }
                self.current_superclass = prev_sup;
                self.emit(Op::BuildClass(ClassBuildSpec {
                    name: name.clone(),
                    superclass: superclass.clone(),
                    interfaces: interfaces.clone(),
                    is_abstract: *is_abstract,
                    static_fields: static_specs,
                    instance_fields: instance_specs,
                    methods: compiled_methods,
                }));
                if self.is_module {
                    self.emit(Op::StoreGlobal(name.clone()));
                } else {
                    let lidx = self.alloc_local(name);
                    self.emit(Op::StoreLocal(lidx));
                }
            }
        }
        Ok(())
    }

    fn compile_expr(&mut self, expr: &Expr) -> Result<(), String> {
        if let Some(folded) = fold_expr(expr) {
            let idx = self.add_const(folded);
            self.emit(Op::LoadConst(idx));
            return Ok(());
        }

        match expr {
            Expr::Literal(lit, bool_opt) => {
                let cv = match (lit, bool_opt) {
                    (_, Some(b)) => ConstVal::Bool(*b),
                    (LiteralVal::Int(i), None) => ConstVal::Int(*i),
                    (LiteralVal::Float(f), None) => ConstVal::Float(*f),
                    (LiteralVal::Str(s), None) => ConstVal::Str(s.clone()),
                    (LiteralVal::None, None) => ConstVal::Null,
                };
                let idx = self.add_const(cv);
                self.emit(Op::LoadConst(idx));
            }
            Expr::Variable(name) => self.emit_load_var(name),
            Expr::Grouping(inner) => self.compile_expr(inner)?,
            Expr::Unary { op, operand } => {
                self.compile_expr(operand)?;
                match op.as_str() {
                    "!" => self.emit(Op::Not),
                    "-" => self.emit(Op::Negate),
                    _ => return Err(format!("Unsupported unary op: {}", op)),
                }
            }
            Expr::Binary { left, op, right } => {
                if op == "&&" {
                    self.compile_expr(left)?;
                    let jf = self.instructions.len();
                    self.emit(Op::JumpIfFalseOrPop(0));
                    self.compile_expr(right)?;
                    self.patch_jump(jf, self.instructions.len());
                    return Ok(());
                }
                if op == "||" {
                    self.compile_expr(left)?;
                    let jt = self.instructions.len();
                    self.emit(Op::JumpIfTrueOrPop(0));
                    self.compile_expr(right)?;
                    self.patch_jump(jt, self.instructions.len());
                    return Ok(());
                }
                self.compile_expr(left)?;
                self.compile_expr(right)?;
                let opc = match op.as_str() {
                    "+" => Op::Add,
                    "-" => Op::Sub,
                    "*" => Op::Mul,
                    "/" => Op::Div,
                    "%" => Op::Mod,
                    "==" => Op::Eq,
                    "!=" => Op::Neq,
                    "<" => Op::Lt,
                    "<=" => Op::Lte,
                    ">" => Op::Gt,
                    ">=" => Op::Gte,
                    _ => return Err(format!("Unsupported binary op: {}", op)),
                };
                self.emit(opc);
            }
            Expr::ListLiteral(elems) => {
                for e in elems {
                    self.compile_expr(e)?;
                }
                self.emit(Op::BuildList(elems.len()));
            }
            Expr::TupleLiteral(elems) => {
                for e in elems {
                    self.compile_expr(e)?;
                }
                self.emit(Op::BuildTuple(elems.len()));
            }
            Expr::DictLiteral(entries) => {
                for (k, v) in entries {
                    self.compile_expr(k)?;
                    self.compile_expr(v)?;
                }
                self.emit(Op::BuildDict(entries.len()));
            }
            Expr::SetLiteral(elems) => {
                for e in elems {
                    self.compile_expr(e)?;
                }
                self.emit(Op::BuildSet(elems.len()));
            }
            Expr::ArrayLiteral(size_expr) => {
                self.compile_expr(size_expr)?;
                self.emit(Op::BuildArray);
            }
            Expr::Subscript { base, index } => {
                self.compile_expr(base)?;
                self.compile_expr(index)?;
                self.emit(Op::LoadSubscript);
            }
            Expr::Member { base, name } => {
                self.compile_expr(base)?;
                self.emit(Op::LoadAttr(name.clone()));
            }
            Expr::Assign { target, value } => match target.as_ref() {
                Expr::Variable(name) => {
                    if self.is_const_var(name) {
                        return Err(format!("Attempt to assign to constant '{}'", name));
                    }
                    // Fast path: i = i + 1 on a local variable
                    if let Expr::Binary { left, op, right } = value.as_ref() {
                        if op == "+" {
                            if let (
                                Expr::Variable(lname),
                                Expr::Literal(LiteralVal::Int(1), None),
                            ) = (left.as_ref(), right.as_ref())
                            {
                                if lname == name && !self.var_types.contains_key(name) {
                                    if let Some(&idx) = self.locals.get(name) {
                                        self.emit(Op::IncLocal(idx));
                                        self.emit(Op::LoadLocal(idx));
                                        return Ok(());
                                    }
                                }
                            }
                        }
                    }
                    self.compile_expr(value)?;
                    if let Some(t) = self.var_types.get(name).cloned() {
                        self.emit(Op::CheckType(t, format!("'{}'", name)));
                    }
                    self.emit(Op::Dup);
                    self.emit_store_var(name);
                }
                Expr::Member { base, name } => {
                    self.compile_expr(base)?;
                    self.compile_expr(value)?;
                    self.emit(Op::StoreAttr(name.clone()));
                }
                Expr::Subscript { base, index } => {
                    self.compile_expr(base)?;
                    self.compile_expr(index)?;
                    self.compile_expr(value)?;
                    self.emit(Op::StoreSubscript);
                }
                _ => return Err("Invalid assignment target".to_string()),
            },
            Expr::FunctionExpr { params, param_types, return_type, body } => {
                let code = self.compile_function("<lambda>", params, param_types, return_type.as_ref(), body)?;
                let idx = self.add_const(ConstVal::Code(code));
                self.emit(Op::MakeFunction(idx));
            }
            Expr::Call { callee, arguments } => {
                self.compile_expr(callee)?;
                for a in arguments {
                    self.compile_expr(a)?;
                }
                self.emit(Op::Call(arguments.len()));
            }
            Expr::MatchExpr { value, arms } => {
                self.compile_match(value, arms, true)?;
            }
            Expr::IsPattern { expr, pattern } => {
                self.compile_expr(expr)?;
                let pat_idx = self.add_const(ConstVal::Pattern(pattern.clone()));
                self.emit(Op::MatchPattern(pat_idx));
                let j_fail = self.instructions.len();
                self.emit(Op::JumpIfNone(0));

                let mut vnames = Vec::new();
                collect_pattern_vars(pattern, &mut vnames);
                if !vnames.is_empty() {
                    let b_idx = self.new_temp();
                    self.emit(Op::StoreLocal(b_idx));
                    for vn in vnames {
                        self.emit(Op::LoadLocal(b_idx));
                        self.emit(Op::LoadAttr(vn.clone()));
                        if !self.is_module && self.nested_refs.contains(&vn) {
                            self.cell_vars.insert(vn.clone());
                            self.emit(Op::StoreDeref(vn));
                        } else {
                            let vloc = self.alloc_local(&vn);
                            self.emit(Op::StoreLocal(vloc));
                        }
                    }
                } else {
                    self.emit(Op::Pop);
                }

                let t_idx = self.add_const(ConstVal::Bool(true));
                self.emit(Op::LoadConst(t_idx));
                let j_end = self.instructions.len();
                self.emit(Op::Jump(0));

                let fail_pos = self.instructions.len();
                self.patch_jump(j_fail, fail_pos);
                let f_idx = self.add_const(ConstVal::Bool(false));
                self.emit(Op::LoadConst(f_idx));
                self.patch_jump(j_end, self.instructions.len());
            }
            Expr::SuperMember { method } => {
                let sup = self
                    .current_superclass
                    .clone()
                    .ok_or_else(|| "'super' used outside of a subclass".to_string())?;
                self.emit_load_var("this");
                self.emit(Op::LoadSuper(sup, method.clone()));
            }
        }
        Ok(())
    }

    fn compile_match(&mut self, value: &Expr, arms: &[CaseArm], is_expr: bool) -> Result<(), String> {
        let val_idx = self.new_temp();
        self.compile_expr(value)?;
        self.emit(Op::StoreLocal(val_idx));

        let mut end_jumps = Vec::new();
        for arm in arms {
            let saved_locals = self.locals.clone();
            self.emit(Op::LoadLocal(val_idx));
            let pat_idx = self.add_const(ConstVal::Pattern(arm.pattern.clone()));
            self.emit(Op::MatchPattern(pat_idx));
            let j_next = self.instructions.len();
            self.emit(Op::JumpIfNone(0));

            let mut vnames = Vec::new();
            collect_pattern_vars(&arm.pattern, &mut vnames);
            if !vnames.is_empty() {
                let b_idx = self.new_temp();
                self.emit(Op::StoreLocal(b_idx));
                for vn in vnames {
                    self.emit(Op::LoadLocal(b_idx));
                    self.emit(Op::LoadAttr(vn.clone()));
                    if !self.is_module && self.nested_refs.contains(&vn) {
                        self.cell_vars.insert(vn.clone());
                        self.emit(Op::StoreDeref(vn));
                    } else {
                        let vloc = self.alloc_local(&vn);
                        self.emit(Op::StoreLocal(vloc));
                    }
                }
            } else {
                self.emit(Op::Pop);
            }

            let j_guard = if let Some(g) = &arm.guard {
                self.compile_expr(g)?;
                let j = self.instructions.len();
                self.emit(Op::JumpIfFalse(0));
                Some(j)
            } else {
                None
            };

            if is_expr {
                if arm.body.is_empty() {
                    let n = self.add_const(ConstVal::Null);
                    self.emit(Op::LoadConst(n));
                } else {
                    for s in &arm.body[..arm.body.len() - 1] {
                        self.compile_stmt(s)?;
                    }
                    match arm.body.last().unwrap() {
                        Stmt::ExprStmt(e) => self.compile_expr(e)?,
                        other => {
                            self.compile_stmt(other)?;
                            let n = self.add_const(ConstVal::Null);
                            self.emit(Op::LoadConst(n));
                        }
                    }
                }
            } else {
                for s in &arm.body {
                    self.compile_stmt(s)?;
                }
            }

            let j_end = self.instructions.len();
            self.emit(Op::Jump(0));
            end_jumps.push(j_end);

            let next_pos = self.instructions.len();
            self.patch_jump(j_next, next_pos);
            if let Some(jg) = j_guard {
                self.patch_jump(jg, next_pos);
            }
            self.locals = saved_locals;
        }

        if is_expr {
            let n = self.add_const(ConstVal::Null);
            self.emit(Op::LoadConst(n));
        }

        let end_pos = self.instructions.len();
        for j in end_jumps {
            self.patch_jump(j, end_pos);
        }
        Ok(())
    }
}
