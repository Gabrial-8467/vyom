use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use crate::ast::{Expr, Stmt};
use crate::lexer::{Lexer, LiteralVal};
use crate::parser::Parser;

#[derive(Clone, Debug)]
struct FnSig {
    params: Vec<String>,
    param_types: HashMap<String, String>,
    return_type: Option<String>,
}

pub struct TypeChecker {
    scopes: Vec<HashMap<String, String>>,
    functions: HashMap<String, FnSig>,
    interfaces: HashMap<String, Vec<(String, usize)>>,
    class_methods: HashMap<String, HashMap<String, usize>>,
    abstract_methods: HashMap<String, Vec<String>>,
    current_return_type: Option<String>,
    pub base_dir: PathBuf,
    loaded_imports: HashSet<PathBuf>,
}

impl TypeChecker {
    pub fn new() -> Self {
        Self {
            scopes: vec![HashMap::new()],
            functions: HashMap::new(),
            interfaces: HashMap::new(),
            class_methods: HashMap::new(),
            abstract_methods: HashMap::new(),
            current_return_type: None,
            base_dir: std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")),
            loaded_imports: HashSet::new(),
        }
    }

    pub fn check(&mut self, stmts: &[Stmt]) -> Result<(), String> {
        // Pre-register top-level function and interface signatures for mutual recursion
        for s in stmts {
            match s {
                Stmt::FunctionStmt {
                    name,
                    params,
                    param_types,
                    return_type,
                    ..
                } => {
                    self.functions.insert(
                        name.clone(),
                        FnSig {
                            params: params.clone(),
                            param_types: param_types.clone(),
                            return_type: return_type.clone(),
                        },
                    );
                    self.define(name, format!("fn({})", params.len()));
                }
                Stmt::InterfaceStmt { name, methods } => {
                    let reqs: Vec<(String, usize)> = methods
                        .iter()
                        .map(|m| (m.name.clone(), m.params.len()))
                        .collect();
                    self.interfaces.insert(name.clone(), reqs);
                    self.define(name, name.clone());
                }
                _ => {}
            }
        }
        for s in stmts {
            self.check_stmt(s)?;
        }
        Ok(())
    }

    fn push(&mut self) {
        self.scopes.push(HashMap::new());
    }

    fn pop(&mut self) {
        self.scopes.pop();
    }

    fn define(&mut self, name: &str, ty: String) {
        if let Some(top) = self.scopes.last_mut() {
            top.insert(name.to_string(), ty);
        }
    }

    fn lookup(&self, name: &str) -> Option<String> {
        for sc in self.scopes.iter().rev() {
            if let Some(t) = sc.get(name) {
                return Some(t.clone());
            }
        }
        None
    }

    fn compatible(&self, actual: &str, expected: &str) -> bool {
        let actual = actual.trim();
        let expected = expected.trim();
        let expected_parts: Vec<&str> = expected.split('|').map(|s| s.trim()).collect();
        if expected_parts.contains(&actual) {
            return true;
        }
        if expected_parts.contains(&"any") || expected_parts.contains(&"object") {
            return true;
        }
        if actual == "any" || actual == "object" {
            return true;
        }
        let actual_parts: Vec<&str> = actual.split('|').map(|s| s.trim()).collect();
        if actual_parts.len() > 1 {
            return actual_parts.iter().all(|a| self.compatible(a, expected));
        }
        if (actual == "int" || actual == "float") && expected_parts.contains(&"number") {
            return true;
        }
        if actual == "str" && expected_parts.contains(&"string") {
            return true;
        }
        if actual == "string" && expected_parts.contains(&"str") {
            return true;
        }
        if actual.starts_with("list[") && actual.ends_with(']') {
            let a_in = &actual[5..actual.len() - 1];
            return expected_parts.iter().any(|e| {
                *e == "list"
                    || (e.starts_with("list[")
                        && e.ends_with(']')
                        && self.compatible(a_in, &e[5..e.len() - 1]))
            });
        }
        false
    }

    fn check_stmt(&mut self, stmt: &Stmt) -> Result<(), String> {
        match stmt {
            Stmt::LetStmt {
                name,
                initializer,
                type_ann,
                ..
            } => {
                let inferred = if let Some(init) = initializer {
                    self.infer_expr(init)?
                } else {
                    "null".to_string()
                };
                let declared = type_ann.clone().unwrap_or_else(|| inferred.clone());
                if let Some(ann) = type_ann {
                    if !self.compatible(&inferred, ann) {
                        return Err(format!(
                            "Type mismatch for '{}': expected {}, got {}",
                            name, ann, inferred
                        ));
                    }
                }
                self.define(name, declared);
            }
            Stmt::ExprStmt(e) | Stmt::PrintStmt(e) | Stmt::ThrowStmt(e) => {
                self.infer_expr(e)?;
            }
            Stmt::BlockStmt(stmts) => {
                self.push();
                for s in stmts {
                    self.check_stmt(s)?;
                }
                self.pop();
            }
            Stmt::IfStmt {
                condition,
                then_branch,
                else_branch,
            } => {
                self.infer_expr(condition)?;
                self.check_stmt(then_branch)?;
                if let Some(eb) = else_branch {
                    self.check_stmt(eb)?;
                }
            }
            Stmt::WhileStmt { condition, body } => {
                self.infer_expr(condition)?;
                self.check_stmt(body)?;
            }
            Stmt::ForStmt {
                name,
                start,
                end,
                step,
                body,
            } => {
                let st = self.infer_expr(start)?;
                let et = self.infer_expr(end)?;
                let step_t = if let Some(sp) = step {
                    self.infer_expr(sp)?
                } else {
                    "int".to_string()
                };
                let is_num = |t: &str| matches!(t, "int" | "float" | "number" | "any");
                if !is_num(&st) {
                    return Err(format!("For-loop start must be a number, got '{st}'."));
                }
                if !is_num(&et) {
                    return Err(format!("For-loop end must be a number, got '{et}'."));
                }
                if !is_num(&step_t) {
                    return Err(format!("For-loop step must be a number, got '{step_t}'."));
                }
                let loop_t = if st == "int" && et == "int" && step_t == "int" {
                    "int"
                } else {
                    "number"
                };
                self.push();
                self.define(name, loop_t.to_string());
                for s in body {
                    self.check_stmt(s)?;
                }
                self.pop();
            }
            Stmt::LoopStmt(body) => {
                for s in body {
                    self.check_stmt(s)?;
                }
            }
            Stmt::FunctionStmt {
                name,
                params,
                param_types,
                return_type,
                body,
            } => {
                let sig = FnSig {
                    params: params.clone(),
                    param_types: param_types.clone(),
                    return_type: return_type.clone(),
                };
                self.functions.insert(name.clone(), sig.clone());
                self.define(name, format!("fn({})", params.len()));

                let prev_ret = self.current_return_type.clone();
                self.current_return_type = return_type.clone();
                self.push();
                for p in params {
                    let pt = param_types
                        .get(p)
                        .cloned()
                        .unwrap_or_else(|| "any".to_string());
                    self.define(p, pt);
                }
                for s in body {
                    self.check_stmt(s)?;
                }
                self.pop();
                self.current_return_type = prev_ret;
            }
            Stmt::ReturnStmt(val) => {
                if let Some(expected) = self.current_return_type.clone() {
                    let actual = if let Some(v) = val {
                        self.infer_expr(v)?
                    } else {
                        "null".to_string()
                    };
                    if !self.compatible(&actual, &expected) {
                        return Err(format!(
                            "Type mismatch for return: expected {}, got {}",
                            expected, actual
                        ));
                    }
                } else if let Some(v) = val {
                    self.infer_expr(v)?;
                }
            }
            Stmt::TryCatchStmt {
                try_block,
                catch_name,
                catch_block,
            } => {
                self.push();
                for s in try_block {
                    self.check_stmt(s)?;
                }
                self.pop();
                self.push();
                self.define(catch_name, "string".to_string());
                for s in catch_block {
                    self.check_stmt(s)?;
                }
                self.pop();
            }
            Stmt::MatchStmt { value, arms } => {
                self.infer_expr(value)?;
                for arm in arms {
                    if let Some(g) = &arm.guard {
                        self.infer_expr(g)?;
                    }
                    self.push();
                    for s in &arm.body {
                        self.check_stmt(s)?;
                    }
                    self.pop();
                }
            }
            Stmt::InterfaceStmt { name, methods } => {
                let reqs: Vec<(String, usize)> = methods
                    .iter()
                    .map(|m| (m.name.clone(), m.params.len()))
                    .collect();
                self.interfaces.insert(name.clone(), reqs);
                self.define(name, name.clone());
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
                let mut all_methods: HashMap<String, usize> = HashMap::new();
                let mut pending_abstract: Vec<String> = Vec::new();
                if let Some(sup) = superclass {
                    if self.lookup(sup).is_none() {
                        return Err(format!("Undefined superclass '{}'", sup));
                    }
                    if let Some(sup_m) = self.class_methods.get(sup) {
                        all_methods.extend(sup_m.clone());
                    }
                    if let Some(sup_abs) = self.abstract_methods.get(sup) {
                        pending_abstract.extend(sup_abs.clone());
                    }
                }
                for m in methods {
                    if m.is_abstract {
                        if !pending_abstract.contains(&m.name) {
                            pending_abstract.push(m.name.clone());
                        }
                    } else {
                        pending_abstract.retain(|a| a != &m.name);
                        all_methods.insert(m.name.clone(), m.params.len());
                    }
                }
                if !*is_abstract && !pending_abstract.is_empty() {
                    return Err(format!(
                        "Concrete class '{}' must implement abstract method(s): {}",
                        name,
                        pending_abstract.join(", ")
                    ));
                }
                for iface in interfaces {
                    let Some(reqs) = self.interfaces.get(iface) else {
                        return Err(format!("Undefined interface '{}'", iface));
                    };
                    for (mname, arity) in reqs {
                        match all_methods.get(mname) {
                            Some(got) if got == arity => {}
                            Some(got) => {
                                return Err(format!(
                                    "Class '{}' method '{}' has {} params, interface '{}' requires {}",
                                    name, mname, got, iface, arity
                                ));
                            }
                            None => {
                                return Err(format!(
                                    "Class '{}' must implement method '{}' from interface '{}'",
                                    name, mname, iface
                                ));
                            }
                        }
                    }
                }
                self.class_methods.insert(name.clone(), all_methods);
                self.abstract_methods.insert(name.clone(), pending_abstract);
                self.define(name, name.clone());

                for f in static_fields.iter().chain(instance_fields.iter()) {
                    if let Some(init) = &f.initializer {
                        self.infer_expr(init)?;
                    }
                }
                for m in methods {
                    if m.is_abstract {
                        continue;
                    }
                    let prev_ret = self.current_return_type.clone();
                    self.current_return_type = m.return_type.clone();
                    self.push();
                    if !m.is_static {
                        self.define("this", name.clone());
                    }
                    for p in &m.params {
                        let pt = m
                            .param_types
                            .get(p)
                            .cloned()
                            .unwrap_or_else(|| "any".to_string());
                        self.define(p, pt);
                    }
                    for s in &m.body {
                        self.check_stmt(s)?;
                    }
                    self.pop();
                    self.current_return_type = prev_ret;
                }
            }
            Stmt::ImportStmt(rel_path) => {
                let resolved = self.base_dir.join(rel_path);
                let canonical = std::fs::canonicalize(&resolved).unwrap_or_else(|_| resolved.clone());
                if !self.loaded_imports.contains(&canonical) {
                    self.loaded_imports.insert(canonical.clone());
                    if let Ok(src) = std::fs::read_to_string(&canonical) {
                        let tokens = Lexer::new(&src).lex()?;
                        let stmts = Parser::new(tokens).parse()?;
                        let prev_dir = self.base_dir.clone();
                        if let Some(parent) = canonical.parent() {
                            self.base_dir = parent.to_path_buf();
                        }
                        let res = self.check(&stmts);
                        self.base_dir = prev_dir;
                        res?;
                    }
                }
            }
            Stmt::BreakStmt | Stmt::Line(_) => {}
        }
        Ok(())
    }

    fn infer_expr(&mut self, expr: &Expr) -> Result<String, String> {
        match expr {
            Expr::Literal(lit, bool_opt) => Ok(match (lit, bool_opt) {
                (_, Some(_)) => "bool".to_string(),
                (LiteralVal::Int(_), None) => "int".to_string(),
                (LiteralVal::Float(_), None) => "float".to_string(),
                (LiteralVal::Str(_), None) => "string".to_string(),
                (LiteralVal::None, None) => "null".to_string(),
            }),
            Expr::Variable(name) => Ok(self.lookup(name).unwrap_or_else(|| "any".to_string())),
            Expr::Grouping(inner) => self.infer_expr(inner),
            Expr::Unary { op, operand } => {
                let t = self.infer_expr(operand)?;
                if op == "!" {
                    return Ok("bool".to_string());
                }
                if op == "-" {
                    if t != "any" && !self.compatible(&t, "number") {
                        return Err(format!("Unary '-' requires number, got {}", t));
                    }
                    return Ok(t);
                }
                Ok("any".to_string())
            }
            Expr::Binary { left, op, right } => {
                let lt = self.infer_expr(left)?;
                let rt = self.infer_expr(right)?;
                if matches!(op.as_str(), "==" | "!=" | "<" | "<=" | ">" | ">=" | "&&" | "||") {
                    return Ok("bool".to_string());
                }
                if op == "+" {
                    if lt == "string" || rt == "string" {
                        return Ok("string".to_string());
                    }
                    if lt == "int" && rt == "int" {
                        return Ok("int".to_string());
                    }
                    if self.compatible(&lt, "number") && self.compatible(&rt, "number") {
                        return Ok("number".to_string());
                    }
                    return Ok("any".to_string());
                }
                if matches!(op.as_str(), "-" | "*" | "/" | "%") {
                    if op != "/" && lt == "int" && rt == "int" {
                        return Ok("int".to_string());
                    }
                    if op == "/"
                        && self.compatible(&lt, "number")
                        && self.compatible(&rt, "number")
                    {
                        return Ok("float".to_string());
                    }
                    if self.compatible(&lt, "number") && self.compatible(&rt, "number") {
                        return Ok("number".to_string());
                    }
                }
                Ok("any".to_string())
            }
            Expr::Assign { target, value } => {
                let vt = self.infer_expr(value)?;
                if let Expr::Variable(name) = target.as_ref() {
                    if let Some(tt) = self.lookup(name) {
                        if !self.compatible(&vt, &tt) {
                            return Err(format!(
                                "Type mismatch for '{}': expected {}, got {}",
                                name, tt, vt
                            ));
                        }
                        return Ok(tt);
                    }
                }
                Ok(vt)
            }
            Expr::Call { callee, arguments } => {
                if let Expr::Variable(name) = callee.as_ref() {
                    if let Some(sig) = self.functions.get(name).cloned() {
                        if arguments.len() != sig.params.len() {
                            return Err(format!(
                                "Function '{}' expects {} args, got {}",
                                name,
                                sig.params.len(),
                                arguments.len()
                            ));
                        }
                        for (arg, p) in arguments.iter().zip(sig.params.iter()) {
                            let actual = self.infer_expr(arg)?;
                            let expected = sig
                                .param_types
                                .get(p)
                                .cloned()
                                .unwrap_or_else(|| "any".to_string());
                            if !self.compatible(&actual, &expected) {
                                return Err(format!(
                                    "Argument type mismatch for '{}.{}': expected {}, got {}",
                                    name, p, expected, actual
                                ));
                            }
                        }
                        return Ok(sig.return_type.unwrap_or_else(|| "any".to_string()));
                    }
                }
                for a in arguments {
                    self.infer_expr(a)?;
                }
                Ok("any".to_string())
            }
            Expr::ListLiteral(_) => Ok("list".to_string()),
            Expr::TupleLiteral(_) => Ok("tuple".to_string()),
            Expr::DictLiteral(_) => Ok("dict".to_string()),
            Expr::SetLiteral(_) => Ok("set".to_string()),
            Expr::ArrayLiteral(_) => Ok("array".to_string()),
            Expr::FunctionExpr {
                params,
                param_types,
                return_type,
                body,
            } => {
                self.push();
                for p in params {
                    let pt = param_types
                        .get(p)
                        .cloned()
                        .unwrap_or_else(|| "any".to_string());
                    self.define(p, pt);
                }
                let prev_ret = self.current_return_type.take();
                self.current_return_type = return_type.clone();
                let res: Result<(), String> = (|| {
                    for s in body {
                        self.check_stmt(s)?;
                    }
                    Ok(())
                })();
                self.current_return_type = prev_ret;
                self.pop();
                res?;
                Ok(format!("fn({})", params.len()))
            }
            Expr::IsPattern { expr, .. } => {
                self.infer_expr(expr)?;
                Ok("bool".to_string())
            }
            Expr::SuperMember { .. } => Ok("any".to_string()),
            Expr::MatchExpr { value, arms } => {
                self.infer_expr(value)?;
                for arm in arms {
                    if let Some(g) = &arm.guard {
                        self.infer_expr(g)?;
                    }
                    self.push();
                    for s in &arm.body {
                        self.check_stmt(s)?;
                    }
                    self.pop();
                }
                Ok("any".to_string())
            }
            Expr::Member { base, .. } => {
                self.infer_expr(base)?;
                Ok("any".to_string())
            }
            Expr::Subscript { base, index } => {
                self.infer_expr(base)?;
                self.infer_expr(index)?;
                Ok("any".to_string())
            }
        }
    }
}
