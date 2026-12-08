use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use crate::ast::{Pattern, Visibility};
use crate::compiler::{Code, ConstVal, Op};
use crate::lexer::LiteralVal;

#[derive(Clone, Debug)]
pub enum Value {
    Null,
    Bool(bool),
    Int(i64),
    Float(f64),
    Str(String),
    List(Rc<RefCell<Vec<Value>>>),
    Tuple(Vec<Value>),
    Dict(Rc<RefCell<HashMap<String, Value>>>),
    Set(Rc<RefCell<Vec<Value>>>),
    Array(Rc<RefCell<Vec<Value>>>),
    Function(Rc<FuncObj>),
    Class(Rc<ClassObj>),
    Instance(Rc<InstanceObj>),
    BoundMethod(Rc<InstanceObj>, Rc<FuncObj>),
    Builtin(String),
}

#[derive(Debug, Clone)]
pub struct MethodEntry {
    pub func: Rc<FuncObj>,
    pub visibility: Visibility,
    pub owner: String,
}

#[derive(Debug, Clone)]
pub struct StaticField {
    pub value: Value,
    pub is_const: bool,
    pub visibility: Visibility,
}

#[derive(Debug)]
pub struct ClassObj {
    pub name: String,
    pub superclass: Option<Rc<ClassObj>>,
    pub interfaces: Vec<String>,
    pub is_abstract: bool,
    pub methods: HashMap<String, MethodEntry>,
    pub static_methods: HashMap<String, MethodEntry>,
    pub static_fields: RefCell<HashMap<String, StaticField>>,
}

impl ClassObj {
    pub fn find_method(&self, name: &str) -> Option<MethodEntry> {
        if let Some(m) = self.methods.get(name) {
            return Some(m.clone());
        }
        if let Some(sup) = &self.superclass {
            return sup.find_method(name);
        }
        None
    }

    pub fn find_static_method(&self, name: &str) -> Option<MethodEntry> {
        if let Some(m) = self.static_methods.get(name) {
            return Some(m.clone());
        }
        if let Some(sup) = &self.superclass {
            return sup.find_static_method(name);
        }
        None
    }

    pub fn is_subclass_of(&self, target: &str) -> bool {
        if self.name == target || self.interfaces.iter().any(|i| i == target) {
            return true;
        }
        if let Some(sup) = &self.superclass {
            return sup.is_subclass_of(target);
        }
        false
    }
}

#[derive(Debug)]
pub struct InstanceObj {
    pub class: Rc<ClassObj>,
    pub fields: RefCell<HashMap<String, Value>>,
}

#[derive(Debug)]
pub struct FuncObj {
    pub code: Code,
    pub closure: HashMap<String, Rc<RefCell<Value>>>,
}

impl Value {
    pub fn is_truthy(&self) -> bool {
        match self {
            Value::Null => false,
            Value::Bool(b) => *b,
            Value::Int(i) => *i != 0,
            Value::Float(f) => *f != 0.0,
            Value::Str(s) => !s.is_empty(),
            Value::List(l) => !l.borrow().is_empty(),
            Value::Tuple(t) => !t.is_empty(),
            Value::Dict(d) => !d.borrow().is_empty(),
            Value::Set(s) => !s.borrow().is_empty(),
            Value::Array(a) => !a.borrow().is_empty(),
            Value::Function(_) | Value::Class(_) | Value::Instance(_) | Value::BoundMethod(_, _) | Value::Builtin(_) => true,
        }
    }

    pub fn to_display(&self) -> String {
        match self {
            Value::Null => "null".to_string(),
            Value::Bool(b) => if *b { "true" } else { "false" }.to_string(),
            Value::Int(i) => i.to_string(),
            Value::Float(f) => {
                if f.fract() == 0.0 && f.is_finite() {
                    format!("{:.1}", f)
                } else {
                    f.to_string()
                }
            }
            Value::Str(s) => s.clone(),
            Value::List(l) => {
                let parts: Vec<String> = l.borrow().iter().map(|v| v.to_json_repr()).collect();
                format!("[{}]", parts.join(", "))
            }
            Value::Tuple(t) => {
                let parts: Vec<String> = t.iter().map(|v| v.to_repr()).collect();
                if t.len() == 1 {
                    format!("({},)", parts[0])
                } else {
                    format!("({})", parts.join(", "))
                }
            }
            Value::Dict(d) => {
                let parts: Vec<String> = d
                    .borrow()
                    .iter()
                    .map(|(k, v)| format!("'{}': {}", k, v.to_repr()))
                    .collect();
                format!("{{{}}}", parts.join(", "))
            }
            Value::Set(s) => {
                let parts: Vec<String> = s.borrow().iter().map(|v| v.to_repr()).collect();
                format!("RuntimeSet({{{}}})", parts.join(", "))
            }
            Value::Array(a) => {
                let arr = a.borrow();
                let parts: Vec<String> = arr.iter().map(|v| v.to_repr()).collect();
                format!("array[{}][{}]", arr.len(), parts.join(", "))
            }
            Value::Function(f) => format!("<fn {}>", f.code.name),
            Value::Class(c) => format!("<class {}>", c.name),
            Value::Instance(i) => format!("<{} instance>", i.class.name),
            Value::BoundMethod(i, f) => format!("<bound method {}.{}>", i.class.name, f.code.name),
            Value::Builtin(n) => format!("<builtin {}>", n),
        }
    }

    pub fn to_json_repr(&self) -> String {
        match self {
            Value::Str(s) => format!("\"{}\"", s),
            Value::Null => "null".to_string(),
            Value::Bool(b) => if *b { "true" } else { "false" }.to_string(),
            other => other.to_display(),
        }
    }

    pub fn to_repr(&self) -> String {
        match self {
            Value::Str(s) => format!("'{}'", s),
            Value::Null => "None".to_string(),
            Value::Bool(b) => if *b { "True" } else { "False" }.to_string(),
            other => other.to_display(),
        }
    }

    pub fn eq_val(&self, other: &Value) -> bool {
        match (self, other) {
            (Value::Null, Value::Null) => true,
            (Value::Bool(a), Value::Bool(b)) => a == b,
            (Value::Int(a), Value::Int(b)) => a == b,
            (Value::Float(a), Value::Float(b)) => a == b,
            (Value::Int(a), Value::Float(b)) => (*a as f64) == *b,
            (Value::Float(a), Value::Int(b)) => *a == (*b as f64),
            (Value::Str(a), Value::Str(b)) => a == b,
            (Value::List(a), Value::List(b)) => {
                let la = a.borrow();
                let lb = b.borrow();
                la.len() == lb.len() && la.iter().zip(lb.iter()).all(|(x, y)| x.eq_val(y))
            }
            (Value::Tuple(a), Value::Tuple(b)) => {
                a.len() == b.len() && a.iter().zip(b.iter()).all(|(x, y)| x.eq_val(y))
            }
            (Value::Instance(a), Value::Instance(b)) => Rc::ptr_eq(a, b),
            (Value::Class(a), Value::Class(b)) => Rc::ptr_eq(a, b),
            _ => false,
        }
    }

    fn key_string(&self) -> Result<String, String> {
        match self {
            Value::Str(s) => Ok(s.clone()),
            Value::Int(i) => Ok(i.to_string()),
            Value::Float(f) => Ok(f.to_string()),
            Value::Bool(b) => Ok(if *b { "true" } else { "false" }.to_string()),
            _ => Err("Keys must be immutable and hashable".to_string()),
        }
    }
}

pub struct VM {
    pub globals: HashMap<String, Value>,
    stack: Vec<Value>,
    class_stack: Vec<Rc<ClassObj>>,
}

impl VM {
    pub fn new() -> Self {
        let mut globals = HashMap::new();
        for name in [
            "show",
            "toString",
            "len",
            "range",
            "typeOf",
            "assert",
            "readFile",
            "writeFile",
            "Promise",
            "globMatch",
            "matchPattern",
            "regexMatch",
            "regexSearch",
            "regexFindAll",
            "regexMatchDict",
        ] {
            globals.insert(name.to_string(), Value::Builtin(name.to_string()));
        }
        Self {
            globals,
            stack: Vec::with_capacity(1024),
            class_stack: Vec::new(),
        }
    }

    fn check_visibility(&self, vis: Visibility, owner: &str, member: &str) -> Result<(), String> {
        match vis {
            Visibility::Public => Ok(()),
            Visibility::Private => {
                if self.class_stack.last().map(|c| c.name == owner).unwrap_or(false) {
                    Ok(())
                } else {
                    Err(format!("Cannot access private member '{}.{}'", owner, member))
                }
            }
            Visibility::Protected => {
                if self
                    .class_stack
                    .last()
                    .map(|c| c.is_subclass_of(owner))
                    .unwrap_or(false)
                {
                    Ok(())
                } else {
                    Err(format!("Cannot access protected member '{}.{}'", owner, member))
                }
            }
        }
    }

    pub fn run_code(&mut self, code: &Code) -> Result<Value, String> {
        let mut cells: HashMap<String, Rc<RefCell<Value>>> = HashMap::new();
        for cname in &code.cell_vars {
            cells.insert(cname.clone(), Rc::new(RefCell::new(Value::Null)));
        }
        let locals = vec![Value::Null; code.nlocals];
        self.run_frame(code, locals, cells)
    }

    fn call_function(&mut self, func: &FuncObj, args: Vec<Value>) -> Result<Value, String> {
        let code = &func.code;
        if args.len() != code.argcount {
            return Err(format!(
                "Function expected {} args but got {}",
                code.argcount,
                args.len()
            ));
        }
        let mut cells = func.closure.clone();
        for cname in &code.cell_vars {
            cells.insert(cname.clone(), Rc::new(RefCell::new(Value::Null)));
        }
        let mut locals = vec![Value::Null; code.nlocals];
        let mut local_idx = 0usize;
        for (i, arg) in args.into_iter().enumerate() {
            if let Some(cname) = code.param_cells.get(&i) {
                if let Some(cell) = cells.get(cname) {
                    *cell.borrow_mut() = arg;
                }
            } else {
                locals[local_idx] = arg;
                local_idx += 1;
            }
        }
        self.run_frame(code, locals, cells)
    }

    fn call_builtin(&self, name: &str, args: Vec<Value>) -> Result<Value, String> {
        match name {
            "show" => {
                if args.len() == 1 {
                    println!("{}", args[0].to_display());
                } else {
                    let parts: Vec<String> = args.iter().map(|v| v.to_repr()).collect();
                    println!("({})", parts.join(", "));
                }
                Ok(Value::Null)
            }
            "toString" => Ok(Value::Str(
                args.first().map(|v| v.to_display()).unwrap_or_default(),
            )),
            "len" => match args.first() {
                Some(Value::Str(s)) => Ok(Value::Int(s.chars().count() as i64)),
                Some(Value::List(l)) => Ok(Value::Int(l.borrow().len() as i64)),
                Some(Value::Tuple(t)) => Ok(Value::Int(t.len() as i64)),
                Some(Value::Dict(d)) => Ok(Value::Int(d.borrow().len() as i64)),
                Some(Value::Set(s)) => Ok(Value::Int(s.borrow().len() as i64)),
                Some(Value::Array(a)) => Ok(Value::Int(a.borrow().len() as i64)),
                _ => Err("len() unsupported type".to_string()),
            },
            "typeOf" => {
                let t = match args.first() {
                    Some(Value::Null) | None => "null",
                    Some(Value::Bool(_)) => "bool",
                    Some(Value::Int(_)) => "int",
                    Some(Value::Float(_)) => "float",
                    Some(Value::Str(_)) => "string",
                    Some(Value::List(_)) => "list",
                    Some(Value::Tuple(_)) => "tuple",
                    Some(Value::Dict(_)) => "dict",
                    Some(Value::Set(_)) => "set",
                    Some(Value::Array(_)) => "array",
                    Some(Value::Function(_)) | Some(Value::BoundMethod(_, _)) | Some(Value::Builtin(_)) => "function",
                    Some(Value::Class(_)) => "class",
                    Some(Value::Instance(inst)) => return Ok(Value::Str(inst.class.name.clone())),
                };
                Ok(Value::Str(t.to_string()))
            }
            "assert" => {
                if args.first().map(|v| v.is_truthy()).unwrap_or(false) {
                    Ok(Value::Null)
                } else {
                    let msg = args
                        .get(1)
                        .map(|v| v.to_display())
                        .unwrap_or_else(|| "Assertion failed".to_string());
                    Err(msg)
                }
            }
            "Promise" => {
                if let Some(cb) = args.into_iter().next() {
                    let mut d = HashMap::new();
                    d.insert("value".to_string(), cb);
                    d.insert("then".to_string(), Value::Builtin("Promise.then".to_string()));
                    Ok(Value::Dict(Rc::new(RefCell::new(d))))
                } else {
                    Ok(Value::Null)
                }
            }
            "Promise.resolve" => {
                let val = args.into_iter().next().unwrap_or(Value::Null);
                let mut d = HashMap::new();
                d.insert("value".to_string(), val);
                d.insert("then".to_string(), Value::Builtin("Promise.then".to_string()));
                Ok(Value::Dict(Rc::new(RefCell::new(d))))
            }
            "Promise.then" => Ok(Value::Null),
            "readFile" => {
                let path = args
                    .first()
                    .map(|v| v.to_display())
                    .ok_or_else(|| "readFile requires path".to_string())?;
                std::fs::read_to_string(&path)
                    .map(Value::Str)
                    .map_err(|e| e.to_string())
            }
            "writeFile" => {
                let path = args
                    .first()
                    .map(|v| v.to_display())
                    .ok_or_else(|| "writeFile requires path".to_string())?;
                let content = args.get(1).map(|v| v.to_display()).unwrap_or_default();
                std::fs::write(&path, content)
                    .map(|_| Value::Null)
                    .map_err(|e| e.to_string())
            }
            "globMatch" => {
                let pat = args.first().map(|v| v.to_display()).unwrap_or_default();
                let txt = args.get(1).map(|v| v.to_display()).unwrap_or_default();
                Ok(Value::Bool(glob_match_impl(&pat, &txt)))
            }
            "matchPattern" => {
                let a = args.first().cloned().unwrap_or(Value::Null);
                let b = args.get(1).cloned().unwrap_or(Value::Null);
                Ok(Value::Bool(a.eq_val(&b)))
            }
            "regexMatch" => {
                let pat = args.first().map(|v| v.to_display()).unwrap_or_default();
                let txt = args.get(1).map(|v| v.to_display()).unwrap_or_default();
                Ok(regex_match_at(&pat, &txt, 0)
                    .map(|(end, _)| Value::Str(txt[..end].to_string()))
                    .unwrap_or(Value::Null))
            }
            "regexSearch" => {
                let pat = args.first().map(|v| v.to_display()).unwrap_or_default();
                let txt = args.get(1).map(|v| v.to_display()).unwrap_or_default();
                Ok(regex_search_first(&pat, &txt)
                    .map(|(s, e, _)| Value::Str(txt[s..e].to_string()))
                    .unwrap_or(Value::Null))
            }
            "regexFindAll" => {
                let pat = args.first().map(|v| v.to_display()).unwrap_or_default();
                let txt = args.get(1).map(|v| v.to_display()).unwrap_or_default();
                let matches = regex_find_all(&pat, &txt);
                let out: Vec<Value> = matches
                    .into_iter()
                    .map(|m| {
                        let chars: Vec<Value> = m.chars().map(|c| Value::Str(c.to_string())).collect();
                        Value::List(Rc::new(RefCell::new(chars)))
                    })
                    .collect();
                Ok(Value::List(Rc::new(RefCell::new(out))))
            }
            "regexMatchDict" => {
                let pat = args.first().map(|v| v.to_display()).unwrap_or_default();
                let txt = args.get(1).map(|v| v.to_display()).unwrap_or_default();
                if let Some((s, e, caps)) = regex_search_first(&pat, &txt) {
                    let mut d = HashMap::new();
                    d.insert("match".to_string(), Value::Str(txt[s..e].to_string()));
                    for (i, (gname, c)) in caps.into_iter().enumerate() {
                        d.insert((i + 1).to_string(), Value::Str(c.clone()));
                        if let Some(n) = gname {
                            d.insert(n, Value::Str(c));
                        }
                    }
                    Ok(Value::Dict(Rc::new(RefCell::new(d))))
                } else {
                    Ok(Value::Null)
                }
            }
            _ => Err(format!("Unknown builtin '{}'", name)),
        }
    }

    fn match_pattern(val: &Value, pat: &Pattern, out: &mut HashMap<String, Value>) -> bool {
        match pat {
            Pattern::Wildcard => true,
            Pattern::Literal(lit, bool_opt) => {
                let pv = match (lit, bool_opt) {
                    (_, Some(b)) => Value::Bool(*b),
                    (LiteralVal::Int(i), None) => Value::Int(*i),
                    (LiteralVal::Float(f), None) => Value::Float(*f),
                    (LiteralVal::Str(s), None) => Value::Str(s.clone()),
                    (LiteralVal::None, None) => Value::Null,
                };
                val.eq_val(&pv)
            }
            Pattern::Variable(name) => {
                out.insert(name.clone(), val.clone());
                true
            }
            Pattern::Type(t) => match (t.as_str(), val) {
                ("int", Value::Int(_)) => true,
                ("str" | "string", Value::Str(_)) => true,
                ("float", Value::Int(_) | Value::Float(_)) => true,
                ("bool" | "boolean", Value::Bool(_)) => true,
                ("list", Value::List(_)) => true,
                ("tuple", Value::Tuple(_)) => true,
                ("dict", Value::Dict(_)) => true,
                ("set", Value::Set(_)) => true,
                (cname, Value::Instance(inst)) => inst.class.is_subclass_of(cname),
                _ => false,
            },
            Pattern::List(elems) => {
                if let Value::List(l) = val {
                    let b = l.borrow();
                    if b.len() != elems.len() {
                        return false;
                    }
                    let mut sub = out.clone();
                    for (item, ep) in b.iter().zip(elems.iter()) {
                        if !Self::match_pattern(item, ep, &mut sub) {
                            return false;
                        }
                    }
                    *out = sub;
                    true
                } else {
                    false
                }
            }
            Pattern::Tuple(elems) => match val {
                Value::Tuple(t) => {
                    if t.len() != elems.len() {
                        return false;
                    }
                    let mut sub = out.clone();
                    for (item, ep) in t.iter().zip(elems.iter()) {
                        if !Self::match_pattern(item, ep, &mut sub) {
                            return false;
                        }
                    }
                    *out = sub;
                    true
                }
                Value::List(l) => {
                    let b = l.borrow();
                    if b.len() != elems.len() {
                        return false;
                    }
                    let mut sub = out.clone();
                    for (item, ep) in b.iter().zip(elems.iter()) {
                        if !Self::match_pattern(item, ep, &mut sub) {
                            return false;
                        }
                    }
                    *out = sub;
                    true
                }
                _ => false,
            },
            Pattern::Dict(entries) => {
                if let Value::Dict(d) = val {
                    let b = d.borrow();
                    let mut sub = out.clone();
                    for (k, ep) in entries {
                        if let Some(v) = b.get(k) {
                            if !Self::match_pattern(v, ep, &mut sub) {
                                return false;
                            }
                        } else {
                            return false;
                        }
                    }
                    *out = sub;
                    true
                } else {
                    false
                }
            }
            Pattern::Or(subs) => {
                for sp in subs {
                    let mut sub = out.clone();
                    if Self::match_pattern(val, sp, &mut sub) {
                        *out = sub;
                        return true;
                    }
                }
                false
            }
        }
    }

    fn run_frame(
        &mut self,
        code: &Code,
        mut locals: Vec<Value>,
        mut cells: HashMap<String, Rc<RefCell<Value>>>,
    ) -> Result<Value, String> {
        let mut ip: usize = 0;
        let n = code.instructions.len();
        let mut try_stack: Vec<(usize, usize, usize)> = Vec::new();
        let base_stack_len = self.stack.len();

        while ip < n {
            let op = &code.instructions[ip];
            ip += 1;

            let step_res: Result<Option<usize>, String> = (|| {
                match op {
                    Op::LoadConst(idx) => {
                        let v = match &code.consts[*idx] {
                            ConstVal::Null => Value::Null,
                            ConstVal::Bool(b) => Value::Bool(*b),
                            ConstVal::Int(i) => Value::Int(*i),
                            ConstVal::Float(f) => Value::Float(*f),
                            ConstVal::Str(s) => Value::Str(s.clone()),
                            ConstVal::Code(_) | ConstVal::Pattern(_) => Value::Null,
                        };
                        self.stack.push(v);
                    }
                    Op::LoadGlobal(name) => {
                        let v = self.globals.get(name).cloned().unwrap_or(Value::Null);
                        self.stack.push(v);
                    }
                    Op::StoreGlobal(name) => {
                        let v = self.stack.pop().unwrap_or(Value::Null);
                        self.globals.insert(name.clone(), v);
                    }
                    Op::LoadLocal(idx) => {
                        self.stack.push(locals[*idx].clone());
                    }
                    Op::StoreLocal(idx) => {
                        if *idx >= locals.len() {
                            locals.resize(*idx + 1, Value::Null);
                        }
                        locals[*idx] = self.stack.pop().unwrap_or(Value::Null);
                    }
                    Op::LoadDeref(name) => {
                        let v = cells
                            .get(name)
                            .map(|c| c.borrow().clone())
                            .unwrap_or(Value::Null);
                        self.stack.push(v);
                    }
                    Op::StoreDeref(name) => {
                        let v = self.stack.pop().unwrap_or(Value::Null);
                        if let Some(c) = cells.get(name) {
                            *c.borrow_mut() = v;
                        } else {
                            cells.insert(name.clone(), Rc::new(RefCell::new(v)));
                        }
                    }
                    Op::Pop => {
                        self.stack.pop();
                    }
                    Op::Dup => {
                        let v = self.stack.last().cloned().unwrap_or(Value::Null);
                        self.stack.push(v);
                    }
                    Op::Add => {
                        let b = self.stack.pop().unwrap();
                        let a = self.stack.pop().unwrap();
                        let res = match (a, b) {
                            (Value::Str(sa), b) => Value::Str(format!("{}{}", sa, b.to_display())),
                            (a, Value::Str(sb)) => Value::Str(format!("{}{}", a.to_display(), sb)),
                            (Value::Int(x), Value::Int(y)) => Value::Int(x + y),
                            (Value::Float(x), Value::Float(y)) => Value::Float(x + y),
                            (Value::Int(x), Value::Float(y)) => Value::Float((x as f64) + y),
                            (Value::Float(x), Value::Int(y)) => Value::Float(x + (y as f64)),
                            _ => return Err("Unsupported '+' operands".to_string()),
                        };
                        self.stack.push(res);
                    }
                    Op::Sub => {
                        let b = self.stack.pop().unwrap();
                        let a = self.stack.pop().unwrap();
                        let res = match (a, b) {
                            (Value::Int(x), Value::Int(y)) => Value::Int(x - y),
                            (Value::Float(x), Value::Float(y)) => Value::Float(x - y),
                            (Value::Int(x), Value::Float(y)) => Value::Float((x as f64) - y),
                            (Value::Float(x), Value::Int(y)) => Value::Float(x - (y as f64)),
                            _ => return Err("Unsupported '-' operands".to_string()),
                        };
                        self.stack.push(res);
                    }
                    Op::Mul => {
                        let b = self.stack.pop().unwrap();
                        let a = self.stack.pop().unwrap();
                        let res = match (a, b) {
                            (Value::Int(x), Value::Int(y)) => Value::Int(x * y),
                            (Value::Float(x), Value::Float(y)) => Value::Float(x * y),
                            (Value::Int(x), Value::Float(y)) => Value::Float((x as f64) * y),
                            (Value::Float(x), Value::Int(y)) => Value::Float(x * (y as f64)),
                            _ => return Err("Unsupported '*' operands".to_string()),
                        };
                        self.stack.push(res);
                    }
                    Op::Div => {
                        let b = self.stack.pop().unwrap();
                        let a = self.stack.pop().unwrap();
                        let (fa, fb) = match (a, b) {
                            (Value::Int(x), Value::Int(y)) => (x as f64, y as f64),
                            (Value::Float(x), Value::Float(y)) => (x, y),
                            (Value::Int(x), Value::Float(y)) => (x as f64, y),
                            (Value::Float(x), Value::Int(y)) => (x, y as f64),
                            _ => return Err("Unsupported '/' operands".to_string()),
                        };
                        if fb == 0.0 {
                            return Err("division by zero".to_string());
                        }
                        self.stack.push(Value::Float(fa / fb));
                    }
                    Op::Mod => {
                        let b = self.stack.pop().unwrap();
                        let a = self.stack.pop().unwrap();
                        let res = match (a, b) {
                            (Value::Int(x), Value::Int(y)) => Value::Int(x % y),
                            (Value::Float(x), Value::Float(y)) => Value::Float(x % y),
                            _ => return Err("Unsupported '%' operands".to_string()),
                        };
                        self.stack.push(res);
                    }
                    Op::Negate => {
                        let v = self.stack.pop().unwrap();
                        match v {
                            Value::Int(i) => self.stack.push(Value::Int(-i)),
                            Value::Float(f) => self.stack.push(Value::Float(-f)),
                            _ => return Err("Unary '-' expects a number".to_string()),
                        }
                    }
                    Op::Eq => {
                        let b = self.stack.pop().unwrap();
                        let a = self.stack.pop().unwrap();
                        self.stack.push(Value::Bool(a.eq_val(&b)));
                    }
                    Op::Neq => {
                        let b = self.stack.pop().unwrap();
                        let a = self.stack.pop().unwrap();
                        self.stack.push(Value::Bool(!a.eq_val(&b)));
                    }
                    Op::Lt | Op::Lte | Op::Gt | Op::Gte => {
                        let b = self.stack.pop().unwrap();
                        let a = self.stack.pop().unwrap();
                        let (fa, fb) = match (a, b) {
                            (Value::Int(x), Value::Int(y)) => (x as f64, y as f64),
                            (Value::Float(x), Value::Float(y)) => (x, y),
                            (Value::Int(x), Value::Float(y)) => (x as f64, y),
                            (Value::Float(x), Value::Int(y)) => (x, y as f64),
                            _ => return Err("Unsupported comparison operands".to_string()),
                        };
                        let res = match op {
                            Op::Lt => fa < fb,
                            Op::Lte => fa <= fb,
                            Op::Gt => fa > fb,
                            Op::Gte => fa >= fb,
                            _ => unreachable!(),
                        };
                        self.stack.push(Value::Bool(res));
                    }
                    Op::Not => {
                        let v = self.stack.pop().unwrap();
                        self.stack.push(Value::Bool(!v.is_truthy()));
                    }
                    Op::Jump(target) => return Ok(Some(*target)),
                    Op::JumpIfFalse(target) => {
                        let v = self.stack.pop().unwrap();
                        if !v.is_truthy() {
                            return Ok(Some(*target));
                        }
                    }
                    Op::JumpIfFalseOrPop(target) => {
                        if !self.stack.last().unwrap().is_truthy() {
                            return Ok(Some(*target));
                        }
                        self.stack.pop();
                    }
                    Op::JumpIfTrueOrPop(target) => {
                        if self.stack.last().unwrap().is_truthy() {
                            return Ok(Some(*target));
                        }
                        self.stack.pop();
                    }
                    Op::JumpIfNone(target) => {
                        if matches!(self.stack.last(), Some(Value::Null)) {
                            self.stack.pop();
                            return Ok(Some(*target));
                        }
                    }
                    Op::BuildList(cnt) => {
                        let start = self.stack.len() - cnt;
                        let items: Vec<Value> = self.stack.drain(start..).collect();
                        self.stack.push(Value::List(Rc::new(RefCell::new(items))));
                    }
                    Op::BuildTuple(cnt) => {
                        let start = self.stack.len() - cnt;
                        let items: Vec<Value> = self.stack.drain(start..).collect();
                        self.stack.push(Value::Tuple(items));
                    }
                    Op::BuildDict(cnt) => {
                        let start = self.stack.len() - cnt * 2;
                        let flat: Vec<Value> = self.stack.drain(start..).collect();
                        let mut d = HashMap::new();
                        for pair in flat.chunks(2) {
                            let k = pair[0].key_string()?;
                            d.insert(k, pair[1].clone());
                        }
                        self.stack.push(Value::Dict(Rc::new(RefCell::new(d))));
                    }
                    Op::BuildSet(cnt) => {
                        let start = self.stack.len() - cnt;
                        let items: Vec<Value> = self.stack.drain(start..).collect();
                        let mut unique = Vec::new();
                        for it in items {
                            if !unique.iter().any(|u: &Value| u.eq_val(&it)) {
                                unique.push(it);
                            }
                        }
                        self.stack.push(Value::Set(Rc::new(RefCell::new(unique))));
                    }
                    Op::BuildArray => {
                        let sz = match self.stack.pop().unwrap() {
                            Value::Int(i) if i >= 0 => i as usize,
                            _ => return Err("Array size must be non-negative int".to_string()),
                        };
                        self.stack
                            .push(Value::Array(Rc::new(RefCell::new(vec![Value::Null; sz]))));
                    }
                    Op::LoadSubscript => {
                        let idx = self.stack.pop().unwrap();
                        let base = self.stack.pop().unwrap();
                        let res = match (base, idx) {
                            (Value::List(l), Value::Int(i)) => {
                                l.borrow().get(i as usize).cloned().unwrap_or(Value::Null)
                            }
                            (Value::Tuple(t), Value::Int(i)) => {
                                t.get(i as usize).cloned().unwrap_or(Value::Null)
                            }
                            (Value::Array(a), Value::Int(i)) => {
                                a.borrow().get(i as usize).cloned().unwrap_or(Value::Null)
                            }
                            (Value::Dict(d), k) => {
                                let ks = k.key_string()?;
                                d.borrow().get(&ks).cloned().unwrap_or(Value::Null)
                            }
                            _ => return Err("Subscript error".to_string()),
                        };
                        self.stack.push(res);
                    }
                    Op::StoreSubscript => {
                        let val = self.stack.pop().unwrap();
                        let idx = self.stack.pop().unwrap();
                        let base = self.stack.pop().unwrap();
                        match (base, idx) {
                            (Value::List(l), Value::Int(i)) => {
                                l.borrow_mut()[i as usize] = val.clone();
                            }
                            (Value::Array(a), Value::Int(i)) => {
                                a.borrow_mut()[i as usize] = val.clone();
                            }
                            (Value::Dict(d), k) => {
                                let ks = k.key_string()?;
                                d.borrow_mut().insert(ks, val.clone());
                            }
                            _ => return Err("Failed to set subscript".to_string()),
                        }
                        self.stack.push(val);
                    }
                    Op::LoadAttr(name) => {
                        let base = self.stack.pop().unwrap();
                        match base {
                            Value::Dict(d) => {
                                let v = d.borrow().get(name).cloned().unwrap_or(Value::Null);
                                self.stack.push(v);
                            }
                            Value::Instance(inst) => {
                                if let Some(v) = inst.fields.borrow().get(name).cloned() {
                                    self.stack.push(v);
                                } else if let Some(m) = inst.class.find_method(name) {
                                    self.check_visibility(m.visibility, &m.owner, name)?;
                                    self.stack.push(Value::BoundMethod(inst.clone(), m.func));
                                } else {
                                    return Err(format!("'{}' instance has no attribute '{}'", inst.class.name, name));
                                }
                            }
                            Value::Class(cls) => {
                                if let Some(sf) = cls.static_fields.borrow().get(name) {
                                    self.check_visibility(sf.visibility, &cls.name, name)?;
                                    self.stack.push(sf.value.clone());
                                } else if let Some(sm) = cls.find_static_method(name) {
                                    self.check_visibility(sm.visibility, &sm.owner, name)?;
                                    self.stack.push(Value::Function(sm.func));
                                } else {
                                    return Err(format!("Class '{}' has no static member '{}'", cls.name, name));
                                }
                            }
                            Value::Builtin(b) if b == "Promise" && name == "resolve" => {
                                self.stack.push(Value::Builtin("Promise.resolve".to_string()));
                            }
                            _ => return Err(format!("Object has no attribute '{}'", name)),
                        }
                    }
                    Op::StoreAttr(name) => {
                        let val = self.stack.pop().unwrap();
                        let base = self.stack.pop().unwrap();
                        match base {
                            Value::Dict(d) => {
                                d.borrow_mut().insert(name.clone(), val.clone());
                            }
                            Value::Instance(inst) => {
                                inst.fields.borrow_mut().insert(name.clone(), val.clone());
                            }
                            Value::Class(cls) => {
                                let mut fields = cls.static_fields.borrow_mut();
                                if let Some(sf) = fields.get_mut(name) {
                                    self.check_visibility(sf.visibility, &cls.name, name)?;
                                    if sf.is_const {
                                        return Err(format!("Attempt to assign to static constant '{}.{}'", cls.name, name));
                                    }
                                    sf.value = val.clone();
                                } else {
                                    fields.insert(
                                        name.clone(),
                                        StaticField {
                                            value: val.clone(),
                                            is_const: false,
                                            visibility: Visibility::Public,
                                        },
                                    );
                                }
                            }
                            _ => return Err(format!("Cannot set attribute '{}'", name)),
                        }
                        self.stack.push(val);
                    }
                    Op::MakeFunction(idx) => {
                        if let ConstVal::Code(sub_code) = &code.consts[*idx] {
                            let mut closure = HashMap::new();
                            for fv in &sub_code.free_vars {
                                if let Some(cell) = cells.get(fv) {
                                    closure.insert(fv.clone(), cell.clone());
                                }
                            }
                            self.stack.push(Value::Function(Rc::new(FuncObj {
                                code: sub_code.clone(),
                                closure,
                            })));
                        }
                    }
                    Op::Call(argc) => {
                        let start = self.stack.len() - argc;
                        let args: Vec<Value> = self.stack.drain(start..).collect();
                        let callee = self.stack.pop().unwrap();
                        let out = match callee {
                            Value::Function(f) => self.call_function(&f, args)?,
                            Value::BoundMethod(inst, f) => {
                                let mut full_args = Vec::with_capacity(args.len() + 1);
                                full_args.push(Value::Instance(inst.clone()));
                                full_args.extend(args);
                                self.class_stack.push(inst.class.clone());
                                let res = self.call_function(&f, full_args);
                                self.class_stack.pop();
                                res?
                            }
                            Value::Class(cls) => {
                                if cls.is_abstract {
                                    return Err(format!("Cannot instantiate abstract class '{}'", cls.name));
                                }
                                let inst = Rc::new(InstanceObj {
                                    class: cls.clone(),
                                    fields: RefCell::new(HashMap::new()),
                                });
                                if let Some(init_m) = cls.find_method("init") {
                                    self.check_visibility(init_m.visibility, &init_m.owner, "init")?;
                                    let mut full_args = Vec::with_capacity(args.len() + 1);
                                    full_args.push(Value::Instance(inst.clone()));
                                    full_args.extend(args);
                                    self.class_stack.push(cls.clone());
                                    let res = self.call_function(&init_m.func, full_args);
                                    self.class_stack.pop();
                                    res?;
                                } else if !args.is_empty() {
                                    return Err(format!("{}() takes 0 arguments but {} were given", cls.name, args.len()));
                                }
                                Value::Instance(inst)
                            }
                            Value::Builtin(b) => self.call_builtin(&b, args)?,
                            other => return Err(format!("not callable: {}", other.to_display())),
                        };
                        self.stack.push(out);
                    }
                    Op::Return => {
                        return Ok(Some(usize::MAX));
                    }
                    Op::Print => {
                        let v = self.stack.pop().unwrap_or(Value::Null);
                        println!("{}", v.to_display());
                    }
                    Op::Throw => {
                        let v = self.stack.pop().unwrap_or(Value::Null);
                        return Err(v.to_display());
                    }
                    Op::SetupTry(catch_ip, catch_slot) => {
                        try_stack.push((*catch_ip, *catch_slot, self.stack.len()));
                    }
                    Op::PopTry => {
                        try_stack.pop();
                    }
                    Op::ForCheck(cur_idx, end_idx, step_idx, exit_ip) => {
                        let (cur, end, step) = match (&locals[*cur_idx], &locals[*end_idx], &locals[*step_idx]) {
                            (Value::Int(c), Value::Int(e), Value::Int(s)) => (*c as f64, *e as f64, *s as f64),
                            (Value::Float(c), Value::Float(e), Value::Float(s)) => (*c, *e, *s),
                            (Value::Int(c), Value::Int(e), Value::Float(s)) => (*c as f64, *e as f64, *s),
                            _ => return Err("for-loop bounds must be numeric".to_string()),
                        };
                        if step == 0.0 {
                            return Err("for-loop 'step' must not be zero".to_string());
                        }
                        let ok = if step > 0.0 { cur <= end } else { cur >= end };
                        if !ok {
                            return Ok(Some(*exit_ip));
                        }
                    }
                    Op::ForStep(cur_idx, step_idx) => {
                        let next = match (&locals[*cur_idx], &locals[*step_idx]) {
                            (Value::Int(c), Value::Int(s)) => Value::Int(c + s),
                            (Value::Float(c), Value::Float(s)) => Value::Float(c + s),
                            (Value::Int(c), Value::Float(s)) => Value::Float((*c as f64) + s),
                            (Value::Float(c), Value::Int(s)) => Value::Float(c + (*s as f64)),
                            _ => return Err("Failed to increment loop variable".to_string()),
                        };
                        locals[*cur_idx] = next;
                    }
                    Op::MatchPattern(idx) => {
                        let val = self.stack.pop().unwrap();
                        if let ConstVal::Pattern(pat) = &code.consts[*idx] {
                            let mut bindings = HashMap::new();
                            if Self::match_pattern(&val, pat, &mut bindings) {
                                self.stack.push(Value::Dict(Rc::new(RefCell::new(bindings))));
                            } else {
                                self.stack.push(Value::Null);
                            }
                        } else {
                            self.stack.push(Value::Null);
                        }
                    }
                    Op::CheckType(type_name, context) => {
                        let val = self.stack.last().unwrap_or(&Value::Null);
                        if !value_matches_type(val, type_name) {
                            return Err(format!(
                                "Type mismatch for {}: expected {}, got {}",
                                context,
                                type_name,
                                val_type_name(val)
                            ));
                        }
                    }
                    Op::BuildClass(spec) => {
                        let superclass = if let Some(sname) = &spec.superclass {
                            match self.globals.get(sname) {
                                Some(Value::Class(c)) => Some(c.clone()),
                                _ => return Err(format!("Superclass '{}' not found", sname)),
                            }
                        } else {
                            None
                        };
                        let nf = spec.static_fields.len();
                        let start = self.stack.len() - nf;
                        let field_vals: Vec<Value> = self.stack.drain(start..).collect();
                        let mut static_fields = HashMap::new();
                        for ((fname, is_const, vis), val) in spec.static_fields.iter().zip(field_vals.into_iter()) {
                            static_fields.insert(
                                fname.clone(),
                                StaticField {
                                    value: val,
                                    is_const: *is_const,
                                    visibility: *vis,
                                },
                            );
                        }

                        let mut methods = HashMap::new();
                        let mut static_methods = HashMap::new();
                        for (mname, cidx, is_static, vis) in &spec.methods {
                            if let ConstVal::Code(mcode) = &code.consts[*cidx] {
                                let mut closure = HashMap::new();
                                for fv in &mcode.free_vars {
                                    if let Some(cell) = cells.get(fv) {
                                        closure.insert(fv.clone(), cell.clone());
                                    }
                                }
                                let entry = MethodEntry {
                                    func: Rc::new(FuncObj {
                                        code: mcode.clone(),
                                        closure,
                                    }),
                                    visibility: *vis,
                                    owner: spec.name.clone(),
                                };
                                if *is_static {
                                    static_methods.insert(mname.clone(), entry);
                                } else {
                                    methods.insert(mname.clone(), entry);
                                }
                            }
                        }
                        self.stack.push(Value::Class(Rc::new(ClassObj {
                            name: spec.name.clone(),
                            superclass,
                            interfaces: spec.interfaces.clone(),
                            is_abstract: spec.is_abstract,
                            methods,
                            static_methods,
                            static_fields: RefCell::new(static_fields),
                        })));
                    }
                    Op::LoadSuper(sup_name, mname) => {
                        let this_val = self.stack.pop().unwrap();
                        let Value::Instance(inst) = this_val else {
                            return Err("'super' requires an instance receiver".to_string());
                        };
                        let Some(Value::Class(sup_cls)) = self.globals.get(sup_name) else {
                            return Err(format!("Superclass '{}' not found", sup_name));
                        };
                        let Some(m) = sup_cls.find_method(mname) else {
                            return Err(format!("Superclass '{}' has no method '{}'", sup_name, mname));
                        };
                        self.check_visibility(m.visibility, &m.owner, mname)?;
                        self.stack.push(Value::BoundMethod(inst, m.func));
                    }
                }
                Ok(None)
            })();

            match step_res {
                Ok(Some(usize::MAX)) => {
                    let res = self.stack.pop().unwrap_or(Value::Null);
                    self.stack.truncate(base_stack_len);
                    return Ok(res);
                }
                Ok(Some(new_ip)) => ip = new_ip,
                Ok(None) => {}
                Err(err) => {
                    if let Some((catch_ip, catch_slot, saved_sp)) = try_stack.pop() {
                        if catch_slot >= locals.len() {
                            locals.resize(catch_slot + 1, Value::Null);
                        }
                        locals[catch_slot] = Value::Str(err);
                        self.stack.truncate(saved_sp);
                        ip = catch_ip;
                    } else {
                        self.stack.truncate(base_stack_len);
                        return Err(err);
                    }
                }
            }
        }

        self.stack.truncate(base_stack_len);
        Ok(Value::Null)
    }
}

fn glob_match_impl(pattern: &str, text: &str) -> bool {
    let p: Vec<char> = pattern.chars().collect();
    let t: Vec<char> = text.chars().collect();
    fn rec(p: &[char], t: &[char]) -> bool {
        if p.is_empty() {
            return t.is_empty();
        }
        if p[0] == '*' {
            if p.len() > 1 && p[1] == '*' {
                for i in 0..=t.len() {
                    if rec(&p[2..], &t[i..]) {
                        return true;
                    }
                }
                return false;
            }
            for i in 0..=t.len() {
                if i > 0 && t[i - 1] == '/' {
                    break;
                }
                if rec(&p[1..], &t[i..]) {
                    return true;
                }
            }
            return false;
        }
        if t.is_empty() {
            return false;
        }
        if p[0] == '?' || p[0] == t[0] {
            return rec(&p[1..], &t[1..]);
        }
        false
    }
    rec(&p, &t)
}

fn regex_char_matches(pat: &[char], ch: char) -> Option<(bool, usize)> {
    if pat.is_empty() {
        return None;
    }
    if pat[0] == '\\' && pat.len() > 1 {
        let ok = match pat[1] {
            'd' => ch.is_ascii_digit(),
            'w' => ch.is_ascii_alphanumeric() || ch == '_',
            's' => ch.is_ascii_whitespace(),
            lit => ch == lit,
        };
        return Some((ok, 2));
    }
    if pat[0] == '.' {
        return Some((ch != '\n', 1));
    }
    if pat[0] == '[' {
        if let Some(close) = pat.iter().position(|&c| c == ']') {
            let inner = &pat[1..close];
            let (neg, body) = if inner.first() == Some(&'^') {
                (true, &inner[1..])
            } else {
                (false, inner)
            };
            let mut matched = false;
            let mut i = 0;
            while i < body.len() {
                if i + 2 < body.len() && body[i + 1] == '-' {
                    if ch >= body[i] && ch <= body[i + 2] {
                        matched = true;
                    }
                    i += 3;
                } else {
                    if ch == body[i] {
                        matched = true;
                    }
                    i += 1;
                }
            }
            return Some((if neg { !matched } else { matched }, close + 1));
        }
    }
    Some((ch == pat[0], 1))
}

fn split_top_level_alt(pat: &[char]) -> Vec<&[char]> {
    let mut branches = Vec::new();
    let mut depth = 0usize;
    let mut in_class = false;
    let mut start = 0usize;
    let mut i = 0usize;
    while i < pat.len() {
        if pat[i] == '\\' {
            i += 2;
            continue;
        }
        if pat[i] == '[' && !in_class {
            in_class = true;
        } else if pat[i] == ']' && in_class {
            in_class = false;
        } else if !in_class {
            if pat[i] == '(' {
                depth += 1;
            } else if pat[i] == ')' && depth > 0 {
                depth -= 1;
            } else if pat[i] == '|' && depth == 0 {
                branches.push(&pat[start..i]);
                start = i + 1;
            }
        }
        i += 1;
    }
    if branches.is_empty() {
        branches.push(pat);
    } else {
        branches.push(&pat[start..]);
    }
    branches
}

fn regex_match_here(
    pat: &[char],
    txt: &[char],
    pos: usize,
    caps: &mut Vec<(Option<String>, String)>,
) -> Option<usize> {
    let alts = split_top_level_alt(pat);
    if alts.len() > 1 {
        for branch in alts {
            let saved_len = caps.len();
            if let Some(end) = regex_match_here(branch, txt, pos, caps) {
                return Some(end);
            }
            caps.truncate(saved_len);
        }
        return None;
    }
    if pat.is_empty() {
        return Some(pos);
    }
    if pat[0] == '$' && pat.len() == 1 {
        return if pos == txt.len() { Some(pos) } else { None };
    }
    if pat[0] == '(' {
        let mut depth = 1usize;
        let mut end = 1usize;
        while end < pat.len() && depth > 0 {
            if pat[end] == '\\' {
                end += 2;
                continue;
            }
            if pat[end] == '(' {
                depth += 1;
            } else if pat[end] == ')' {
                depth -= 1;
            }
            end += 1;
        }
        if depth == 0 {
            let mut inner = &pat[1..end - 1];
            let mut gname: Option<String> = None;
            if inner.len() >= 4 && inner[0] == '?' && inner[1] == 'P' && inner[2] == '<' {
                if let Some(gt) = inner[3..].iter().position(|&c| c == '>') {
                    gname = Some(inner[3..3 + gt].iter().collect());
                    inner = &inner[4 + gt..];
                }
            }
            let rest = &pat[end..];
            let saved_len = caps.len();
            if let Some(g_end) = regex_match_here(inner, txt, pos, caps) {
                let cap: String = txt[pos..g_end].iter().collect();
                caps.insert(saved_len, (gname, cap));
                if let Some(r_end) = regex_match_here(rest, txt, g_end, caps) {
                    return Some(r_end);
                }
                caps.truncate(saved_len);
            }
            return None;
        }
    }
    let (_, atom_len) = regex_char_matches(pat, 'a').unwrap_or((false, 1));
    let quant = pat.get(atom_len).copied();
    if matches!(quant, Some('*') | Some('+') | Some('?')) {
        let q = quant.unwrap();
        let rest = &pat[atom_len + 1..];
        let min_count = if q == '+' { 1 } else { 0 };
        let max_count = if q == '?' { 1 } else { txt.len() - pos };
        let mut count = 0usize;
        while count < max_count && pos + count < txt.len() {
            if let Some((true, _)) = regex_char_matches(&pat[..atom_len], txt[pos + count]) {
                count += 1;
            } else {
                break;
            }
        }
        for c in (min_count..=count).rev() {
            if let Some(end) = regex_match_here(rest, txt, pos + c, caps) {
                return Some(end);
            }
        }
        return None;
    }
    if pos < txt.len() {
        if let Some((true, step)) = regex_char_matches(pat, txt[pos]) {
            return regex_match_here(&pat[step..], txt, pos + 1, caps);
        }
    }
    None
}

fn regex_match_at(pattern: &str, text: &str, start_char: usize) -> Option<(usize, Vec<(Option<String>, String)>)> {
    let pat: Vec<char> = pattern.chars().collect();
    let txt: Vec<char> = text.chars().collect();
    let p_slice = if pat.first() == Some(&'^') { &pat[1..] } else { &pat[..] };
    let mut caps = Vec::new();
    let end_char = regex_match_here(p_slice, &txt, start_char, &mut caps)?;
    let byte_end: usize = txt[..end_char].iter().map(|c| c.len_utf8()).sum();
    Some((byte_end, caps))
}

fn regex_search_first(pattern: &str, text: &str) -> Option<(usize, usize, Vec<(Option<String>, String)>)> {
    let pat: Vec<char> = pattern.chars().collect();
    let txt: Vec<char> = text.chars().collect();
    let anchored = pat.first() == Some(&'^');
    let p_slice = if anchored { &pat[1..] } else { &pat[..] };
    let max_start = if anchored { 0 } else { txt.len() };
    for s in 0..=max_start {
        let mut caps = Vec::new();
        if let Some(e) = regex_match_here(p_slice, &txt, s, &mut caps) {
            let bs: usize = txt[..s].iter().map(|c| c.len_utf8()).sum();
            let be: usize = txt[..e].iter().map(|c| c.len_utf8()).sum();
            return Some((bs, be, caps));
        }
    }
    None
}

fn regex_find_all(pattern: &str, text: &str) -> Vec<String> {
    let pat: Vec<char> = pattern.chars().collect();
    let txt: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    let mut pos = 0usize;
    while pos <= txt.len() {
        let mut caps = Vec::new();
        if let Some(e) = regex_match_here(&pat, &txt, pos, &mut caps) {
            out.push(txt[pos..e].iter().collect());
            pos = if e > pos { e } else { pos + 1 };
        } else {
            pos += 1;
        }
    }
    out
}

fn val_type_name(v: &Value) -> &'static str {
    match v {
        Value::Null => "null",
        Value::Bool(_) => "bool",
        Value::Int(_) => "int",
        Value::Float(_) => "float",
        Value::Str(_) => "string",
        Value::List(_) => "list",
        Value::Tuple(_) => "tuple",
        Value::Dict(_) => "dict",
        Value::Set(_) => "set",
        Value::Array(_) => "array",
        Value::Function(_) | Value::BoundMethod(_, _) | Value::Builtin(_) => "function",
        Value::Class(_) => "class",
        Value::Instance(_) => "instance",
    }
}

fn value_matches_type(val: &Value, expected: &str) -> bool {
    for part in expected.split('|') {
        let t = part.trim();
        let ok = match t {
            "any" | "object" => true,
            "null" | "none" => matches!(val, Value::Null),
            "int" => matches!(val, Value::Int(_)),
            "float" => matches!(val, Value::Float(_)),
            "number" => matches!(val, Value::Int(_) | Value::Float(_)),
            "bool" | "boolean" => matches!(val, Value::Bool(_)),
            "str" | "string" => matches!(val, Value::Str(_)),
            "list" => matches!(val, Value::List(_)),
            "tuple" => matches!(val, Value::Tuple(_)),
            "dict" | "map" | "objectdict" => matches!(val, Value::Dict(_)),
            "set" => matches!(val, Value::Set(_)),
            "array" => matches!(val, Value::Array(_)),
            "function" | "fn" => matches!(val, Value::Function(_) | Value::BoundMethod(_, _) | Value::Builtin(_)),
            s if s.starts_with("list[") && s.ends_with(']') => {
                let inner = &s[5..s.len() - 1];
                matches!(val, Value::List(l) if l.borrow().iter().all(|v| value_matches_type(v, inner)))
            }
            s if s.starts_with("set[") && s.ends_with(']') => {
                let inner = &s[4..s.len() - 1];
                matches!(val, Value::Set(st) if st.borrow().iter().all(|v| value_matches_type(v, inner)))
            }
            cname => matches!(val, Value::Instance(inst) if inst.class.is_subclass_of(cname)),
        };
        if ok {
            return true;
        }
    }
    false
}
