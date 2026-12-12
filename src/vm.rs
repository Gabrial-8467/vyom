use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;

use crate::ast::{Pattern, Visibility};
use crate::compiler::{Code, Compiler, ConstVal, Op};
use crate::lexer::{Lexer, LiteralVal};
use crate::parser::Parser;
use crate::type_checker::TypeChecker;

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
    BoundMethod(Rc<InstanceObj>, Rc<FuncObj>, String),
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
    pub instance_fields: Vec<(String, Value, bool, Visibility)>,
}

impl ClassObj {
    pub fn find_field_meta(&self, name: &str) -> Option<(Visibility, String, bool)> {
        for (fname, _, is_const, vis) in &self.instance_fields {
            if fname == name {
                return Some((*vis, self.name.clone(), *is_const));
            }
        }
        if let Some(sup) = &self.superclass {
            return sup.find_field_meta(name);
        }
        None
    }

    pub fn init_instance_fields(&self, map: &mut HashMap<String, Value>) {
        if let Some(sup) = &self.superclass {
            sup.init_instance_fields(map);
        }
        for (fname, val, _, _) in &self.instance_fields {
            map.insert(fname.clone(), val.clone());
        }
    }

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
            Value::Function(_) | Value::Class(_) | Value::Instance(_) | Value::BoundMethod(_, _, _) | Value::Builtin(_) => true,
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
            Value::BoundMethod(i, f, _) => format!("<bound method {}.{}>", i.class.name, f.code.name),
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
                if Rc::ptr_eq(a, b) {
                    return true;
                }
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DebugStepMode {
    Continue,
    StepInto,
    StepOver(usize),
    StepOut(usize),
}

pub struct DebugState {
    pub breakpoints: HashSet<usize>,
    pub step_mode: DebugStepMode,
    pub last_paused_line: Option<(usize, usize)>, // (call_depth, line)
}

thread_local! {
    static GFX_FONTS: RefCell<Vec<macroquad::prelude::Font>> = RefCell::new(Vec::new());
    static GFX_TEXTURES: RefCell<Vec<macroquad::prelude::Texture2D>> = RefCell::new(Vec::new());
    static GFX_MODELS: RefCell<Vec<macroquad::prelude::Mesh>> = RefCell::new(Vec::new());
    static NET_SOCKETS: RefCell<Vec<std::net::UdpSocket>> = RefCell::new(Vec::new());
    static SFX_SOUNDS: RefCell<Vec<macroquad::audio::Sound>> = RefCell::new(Vec::new());
}

pub struct VM {
    pub globals: HashMap<String, Value>,
    stack: Vec<Value>,
    class_stack: Vec<String>,
    pub base_dir: PathBuf,
    loaded_modules: HashSet<PathBuf>,
    pub call_stack: Vec<String>,
    pub last_trace: Vec<String>,
    pub debug: Option<DebugState>,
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
            "abs",
            "min",
            "max",
            "pow",
            "sqrt",
            "floor",
            "ceil",
            "split",
            "join",
            "trim",
            "push",
            "pop",
            "keys",
            "values",
            "jsonParse",
            "jsonStringify",
            "time",
            "sleep",
            "input",
            "env",
            "toInt",
            "toFloat",
            "gfx_run",
            "gfx_clear",
            "gfx_rect",
            "gfx_circle",
            "gfx_text",
            "gfx_load_font",
            "gfx_text_font",
            "gfx_load_texture",
            "gfx_draw_sprite",
            "gfx_key_down",
            "gfx_mouse_pos",
            "gfx_mouse_down",
            "gfx_touches",
            "gfx_camera_3d",
            "gfx_camera_2d",
            "gfx_cube",
            "gfx_sphere",
            "gfx_grid_3d",
            "gfx_load_obj",
            "gfx_draw_model",
            "net_udp_bind",
            "net_udp_send",
            "net_udp_recv",
            "sfx_load",
            "sfx_play",
        ] {
            globals.insert(name.to_string(), Value::Builtin(name.to_string()));
        }
        Self {
            globals,
            stack: Vec::with_capacity(1024),
            class_stack: Vec::new(),
            base_dir: std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")),
            loaded_modules: HashSet::new(),
            call_stack: Vec::new(),
            last_trace: Vec::new(),
            debug: None,
        }
    }

    pub fn enable_debug(&mut self, breakpoints: HashSet<usize>, stop_on_entry: bool) {
        self.debug = Some(DebugState {
            breakpoints,
            step_mode: if stop_on_entry {
                DebugStepMode::StepInto
            } else {
                DebugStepMode::Continue
            },
            last_paused_line: None,
        });
    }

    fn on_debug_line(&mut self, line: usize, code: &Code, locals: &[Value]) -> Result<(), String> {
        use std::io::{BufRead, Write};
        let depth = self.call_stack.len();
        let should_pause = {
            let Some(dbg) = self.debug.as_ref() else {
                return Ok(());
            };
            if dbg.last_paused_line == Some((depth, line)) {
                false
            } else if dbg.breakpoints.contains(&line) {
                true
            } else {
                match dbg.step_mode {
                    DebugStepMode::Continue => false,
                    DebugStepMode::StepInto => true,
                    DebugStepMode::StepOver(target_depth) => depth <= target_depth,
                    DebugStepMode::StepOut(target_depth) => depth <= target_depth,
                }
            }
        };
        if !should_pause {
            return Ok(());
        }

        let mut locals_json = Vec::new();
        for (idx, val) in locals.iter().enumerate() {
            if let Some(name) = code.local_names.get(&idx) {
                locals_json.push(format!(
                    "{}:{}",
                    json_escape_str(name),
                    json_escape_str(&val.to_repr())
                ));
            }
        }
        let mut globals_json = Vec::new();
        let mut gkeys: Vec<&String> = self.globals.keys().collect();
        gkeys.sort();
        for k in gkeys {
            if let Some(v) = self.globals.get(k) {
                if !matches!(v, Value::Builtin(_)) {
                    globals_json.push(format!(
                        "{}:{}",
                        json_escape_str(k),
                        json_escape_str(&v.to_repr())
                    ));
                }
            }
        }
        let stack_json: Vec<String> = self
            .call_stack
            .iter()
            .rev()
            .map(|f| json_escape_str(f))
            .collect();

        println!(
            "@@VYOM_DBG@@ {{\"event\":\"paused\",\"line\":{},\"stack\":[{}],\"locals\":{{{}}},\"globals\":{{{}}}}}",
            line,
            stack_json.join(","),
            locals_json.join(","),
            globals_json.join(",")
        );
        let _ = std::io::stdout().flush();

        if let Some(dbg) = self.debug.as_mut() {
            dbg.last_paused_line = Some((depth, line));
        }

        let stdin = std::io::stdin();
        let mut locked = stdin.lock();
        loop {
            let mut cmd_line = String::new();
            match locked.read_line(&mut cmd_line) {
                Ok(0) => return Err("Debugger terminated".to_string()),
                Ok(_) => {
                    let trimmed = cmd_line.trim();
                    if trimmed.is_empty() {
                        continue;
                    }
                    let parts: Vec<&str> = trimmed.split_whitespace().collect();
                    match parts[0] {
                        "c" | "continue" => {
                            if let Some(dbg) = self.debug.as_mut() {
                                dbg.step_mode = DebugStepMode::Continue;
                            }
                            return Ok(());
                        }
                        "n" | "next" => {
                            if let Some(dbg) = self.debug.as_mut() {
                                dbg.step_mode = DebugStepMode::StepOver(depth);
                            }
                            return Ok(());
                        }
                        "s" | "step" => {
                            if let Some(dbg) = self.debug.as_mut() {
                                dbg.step_mode = DebugStepMode::StepInto;
                            }
                            return Ok(());
                        }
                        "o" | "out" => {
                            if let Some(dbg) = self.debug.as_mut() {
                                dbg.step_mode = DebugStepMode::StepOut(depth.saturating_sub(1));
                            }
                            return Ok(());
                        }
                        "b" => {
                            if let Some(Ok(bp)) = parts.get(1).map(|p| p.parse::<usize>()) {
                                if let Some(dbg) = self.debug.as_mut() {
                                    dbg.breakpoints.insert(bp);
                                }
                            }
                        }
                        "rb" => {
                            if let Some(Ok(bp)) = parts.get(1).map(|p| p.parse::<usize>()) {
                                if let Some(dbg) = self.debug.as_mut() {
                                    dbg.breakpoints.remove(&bp);
                                }
                            }
                        }
                        "q" | "quit" => return Err("Debugger stopped by user".to_string()),
                        _ => {}
                    }
                }
                Err(e) => return Err(format!("Debugger stdin error: {e}")),
            }
        }
    }

    fn check_visibility(&self, vis: Visibility, owner: &str, member: &str) -> Result<(), String> {
        match vis {
            Visibility::Public => Ok(()),
            Visibility::Private => {
                if self.class_stack.last().map(|c| c == owner).unwrap_or(false) {
                    Ok(())
                } else {
                    Err(format!("Cannot access private member '{}.{}'", owner, member))
                }
            }
            Visibility::Protected => {
                let allowed = if let Some(cur_name) = self.class_stack.last() {
                    if cur_name == owner {
                        true
                    } else if let Some(Value::Class(cls)) = self.globals.get(cur_name) {
                        cls.is_subclass_of(owner)
                    } else {
                        false
                    }
                } else {
                    false
                };
                if allowed {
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

    fn call_builtin(&mut self, name: &str, args: Vec<Value>) -> Result<Value, String> {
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
                    Some(Value::Function(_)) | Some(Value::BoundMethod(_, _, _)) | Some(Value::Builtin(_)) => "function",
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
            "range" => {
                let (start, stop, step) = match args.len() {
                    1 => match args[0] {
                        Value::Int(e) => (0, e, 1),
                        _ => return Err("range() expects int".to_string()),
                    },
                    2 => match (&args[0], &args[1]) {
                        (Value::Int(s), Value::Int(e)) => (*s, *e, 1),
                        _ => return Err("range() expects ints".to_string()),
                    },
                    3 => match (&args[0], &args[1], &args[2]) {
                        (Value::Int(s), Value::Int(e), Value::Int(st)) => (*s, *e, *st),
                        _ => return Err("range() expects ints".to_string()),
                    },
                    _ => return Err("range() takes 1 to 3 arguments".to_string()),
                };
                if step == 0 {
                    return Err("range() step must not be zero".to_string());
                }
                let mut out = Vec::new();
                let mut cur = start;
                while (step > 0 && cur < stop) || (step < 0 && cur > stop) {
                    out.push(Value::Int(cur));
                    match cur.checked_add(step) {
                        Some(next) => cur = next,
                        None => break,
                    }
                }
                Ok(Value::List(Rc::new(RefCell::new(out))))
            }
            "abs" => match args.first() {
                Some(Value::Int(i)) => i
                    .checked_abs()
                    .map(Value::Int)
                    .ok_or_else(|| "integer overflow in abs()".to_string()),
                Some(Value::Float(f)) => Ok(Value::Float(f.abs())),
                _ => Err("abs() expects a number".to_string()),
            },
            "sqrt" => match args.first() {
                Some(Value::Int(i)) if *i >= 0 => Ok(Value::Float((*i as f64).sqrt())),
                Some(Value::Float(f)) if *f >= 0.0 => Ok(Value::Float(f.sqrt())),
                _ => Err("sqrt() expects a non-negative number".to_string()),
            },
            "floor" => match args.first() {
                Some(Value::Int(i)) => Ok(Value::Int(*i)),
                Some(Value::Float(f)) => Ok(Value::Int(f.floor() as i64)),
                _ => Err("floor() expects a number".to_string()),
            },
            "ceil" => match args.first() {
                Some(Value::Int(i)) => Ok(Value::Int(*i)),
                Some(Value::Float(f)) => Ok(Value::Int(f.ceil() as i64)),
                _ => Err("ceil() expects a number".to_string()),
            },
            "pow" => match (args.first(), args.get(1)) {
                (Some(Value::Int(a)), Some(Value::Int(b))) if *b >= 0 => {
                    if *b <= u32::MAX as i64 {
                        a.checked_pow(*b as u32)
                            .map(Value::Int)
                            .ok_or_else(|| "integer overflow in pow()".to_string())
                    } else if *a == 1 {
                        Ok(Value::Int(1))
                    } else if *a == 0 {
                        Ok(Value::Int(0))
                    } else if *a == -1 {
                        Ok(Value::Int(if b % 2 == 0 { 1 } else { -1 }))
                    } else {
                        Err("integer overflow in pow()".to_string())
                    }
                }
                (Some(a), Some(b)) => {
                    let fa = match a {
                        Value::Int(i) => *i as f64,
                        Value::Float(f) => *f,
                        _ => return Err("pow() expects numbers".to_string()),
                    };
                    let fb = match b {
                        Value::Int(i) => *i as f64,
                        Value::Float(f) => *f,
                        _ => return Err("pow() expects numbers".to_string()),
                    };
                    Ok(Value::Float(fa.powf(fb)))
                }
                _ => Err("pow() expects 2 numeric arguments".to_string()),
            },
            "min" | "max" => {
                if args.is_empty() {
                    return Err(format!("{}() requires at least 1 argument", name));
                }
                let is_min = name == "min";
                let mut best = args[0].clone();
                for v in &args[1..] {
                    let (fb, fv) = match (&best, v) {
                        (Value::Int(a), Value::Int(b)) => (*a as f64, *b as f64),
                        (Value::Float(a), Value::Float(b)) => (*a, *b),
                        (Value::Int(a), Value::Float(b)) => (*a as f64, *b),
                        (Value::Float(a), Value::Int(b)) => (*a, *b as f64),
                        _ => return Err(format!("{}() expects numbers", name)),
                    };
                    if (is_min && fv < fb) || (!is_min && fv > fb) {
                        best = v.clone();
                    }
                }
                Ok(best)
            }
            "split" => match (args.first(), args.get(1)) {
                (Some(Value::Str(s)), Some(Value::Str(sep))) => {
                    let parts: Vec<Value> = if sep.is_empty() {
                        s.chars().map(|c| Value::Str(c.to_string())).collect()
                    } else {
                        s.split(sep.as_str()).map(|p| Value::Str(p.to_string())).collect()
                    };
                    Ok(Value::List(Rc::new(RefCell::new(parts))))
                }
                _ => Err("split(str, sep) expects 2 strings".to_string()),
            },
            "join" => match (args.first(), args.get(1)) {
                (Some(Value::List(l)), Some(Value::Str(sep))) => {
                    let parts: Vec<String> = l.borrow().iter().map(|v| v.to_display()).collect();
                    Ok(Value::Str(parts.join(sep)))
                }
                _ => Err("join(list, sep) expects a list and string".to_string()),
            },
            "trim" => match args.first() {
                Some(Value::Str(s)) => Ok(Value::Str(s.trim().to_string())),
                _ => Err("trim() expects a string".to_string()),
            },
            "push" => match (args.first(), args.get(1)) {
                (Some(Value::List(l)), Some(val)) => {
                    l.borrow_mut().push(val.clone());
                    Ok(Value::Int(l.borrow().len() as i64))
                }
                _ => Err("push(list, val) expects a list and value".to_string()),
            },
            "pop" => match args.first() {
                Some(Value::List(l)) => Ok(l.borrow_mut().pop().unwrap_or(Value::Null)),
                _ => Err("pop(list) expects a list".to_string()),
            },
            "keys" => match args.first() {
                Some(Value::Dict(d)) => {
                    let ks: Vec<Value> = d.borrow().keys().map(|k| Value::Str(k.clone())).collect();
                    Ok(Value::List(Rc::new(RefCell::new(ks))))
                }
                _ => Err("keys(dict) expects a dictionary".to_string()),
            },
            "values" => match args.first() {
                Some(Value::Dict(d)) => {
                    let vs: Vec<Value> = d.borrow().values().cloned().collect();
                    Ok(Value::List(Rc::new(RefCell::new(vs))))
                }
                _ => Err("values(dict) expects a dictionary".to_string()),
            },
            "jsonStringify" => {
                let v = args.first().unwrap_or(&Value::Null);
                Ok(Value::Str(value_to_json(v)))
            }
            "jsonParse" => {
                let s = match args.first() {
                    Some(Value::Str(s)) => s,
                    _ => return Err("jsonParse(str) expects a string".to_string()),
                };
                parse_json_value(s)
            }
            "time" => {
                let secs = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_secs_f64())
                    .unwrap_or(0.0);
                Ok(Value::Float(secs))
            }
            "sleep" => {
                let ms = match args.first() {
                    Some(Value::Int(i)) if *i >= 0 => *i as u64,
                    Some(Value::Float(f)) if *f >= 0.0 => *f as u64,
                    _ => return Err("sleep(ms) expects a non-negative number".to_string()),
                };
                std::thread::sleep(std::time::Duration::from_millis(ms));
                Ok(Value::Null)
            }
            "input" => {
                use std::io::Write;
                if let Some(prompt) = args.first() {
                    print!("{}", prompt.to_display());
                    let _ = std::io::stdout().flush();
                }
                let mut line = String::new();
                std::io::stdin()
                    .read_line(&mut line)
                    .map_err(|e| e.to_string())?;
                Ok(Value::Str(line.trim_end_matches(&['\r', '\n'][..]).to_string()))
            }
            "env" => {
                let key = args
                    .first()
                    .map(|v| v.to_display())
                    .ok_or_else(|| "env(name) expects a variable name".to_string())?;
                Ok(std::env::var(&key).map(Value::Str).unwrap_or(Value::Null))
            }
            "toInt" => match args.first() {
                Some(Value::Int(i)) => Ok(Value::Int(*i)),
                Some(Value::Float(f)) => Ok(Value::Int(*f as i64)),
                Some(Value::Bool(b)) => Ok(Value::Int(if *b { 1 } else { 0 })),
                Some(Value::Str(s)) => s
                    .trim()
                    .parse::<i64>()
                    .map(Value::Int)
                    .map_err(|_| format!("Cannot convert '{}' to int", s)),
                _ => Err("toInt() unsupported type".to_string()),
            },
            "toFloat" => match args.first() {
                Some(Value::Float(f)) => Ok(Value::Float(*f)),
                Some(Value::Int(i)) => Ok(Value::Float(*i as f64)),
                Some(Value::Bool(b)) => Ok(Value::Float(if *b { 1.0 } else { 0.0 })),
                Some(Value::Str(s)) => s
                    .trim()
                    .parse::<f64>()
                    .map(Value::Float)
                    .map_err(|_| format!("Cannot convert '{}' to float", s)),
                _ => Err("toFloat() unsupported type".to_string()),
            },
            "gfx_clear" => {
                let val_f64 = |v: Option<&Value>, d: f64| match v {
                    Some(Value::Int(i)) => *i as f64,
                    Some(Value::Float(f)) => *f,
                    _ => d,
                };
                let r = val_f64(args.first(), 0.0) as f32 / 255.0;
                let g = val_f64(args.get(1), 0.0) as f32 / 255.0;
                let b = val_f64(args.get(2), 0.0) as f32 / 255.0;
                macroquad::prelude::clear_background(macroquad::prelude::Color::new(r, g, b, 1.0));
                Ok(Value::Null)
            }
            "gfx_rect" => {
                let val_f64 = |v: Option<&Value>, d: f64| match v {
                    Some(Value::Int(i)) => *i as f64,
                    Some(Value::Float(f)) => *f,
                    _ => d,
                };
                let x = val_f64(args.first(), 0.0) as f32;
                let y = val_f64(args.get(1), 0.0) as f32;
                let w = val_f64(args.get(2), 10.0) as f32;
                let h = val_f64(args.get(3), 10.0) as f32;
                let r = val_f64(args.get(4), 255.0) as f32 / 255.0;
                let g = val_f64(args.get(5), 255.0) as f32 / 255.0;
                let b = val_f64(args.get(6), 255.0) as f32 / 255.0;
                macroquad::prelude::draw_rectangle(
                    x,
                    y,
                    w,
                    h,
                    macroquad::prelude::Color::new(r, g, b, 1.0),
                );
                Ok(Value::Null)
            }
            "gfx_circle" => {
                let val_f64 = |v: Option<&Value>, d: f64| match v {
                    Some(Value::Int(i)) => *i as f64,
                    Some(Value::Float(f)) => *f,
                    _ => d,
                };
                let x = val_f64(args.first(), 0.0) as f32;
                let y = val_f64(args.get(1), 0.0) as f32;
                let rad = val_f64(args.get(2), 10.0) as f32;
                let r = val_f64(args.get(3), 255.0) as f32 / 255.0;
                let g = val_f64(args.get(4), 255.0) as f32 / 255.0;
                let b = val_f64(args.get(5), 255.0) as f32 / 255.0;
                macroquad::prelude::draw_circle(
                    x,
                    y,
                    rad,
                    macroquad::prelude::Color::new(r, g, b, 1.0),
                );
                Ok(Value::Null)
            }
            "gfx_text" => {
                let val_f64 = |v: Option<&Value>, d: f64| match v {
                    Some(Value::Int(i)) => *i as f64,
                    Some(Value::Float(f)) => *f,
                    _ => d,
                };
                let txt = args
                    .first()
                    .map(|v| v.to_display())
                    .unwrap_or_default();
                let x = val_f64(args.get(1), 0.0) as f32;
                let y = val_f64(args.get(2), 0.0) as f32;
                let size = val_f64(args.get(3), 20.0) as f32;
                let r = val_f64(args.get(4), 255.0) as f32 / 255.0;
                let g = val_f64(args.get(5), 255.0) as f32 / 255.0;
                let b = val_f64(args.get(6), 255.0) as f32 / 255.0;
                macroquad::prelude::draw_text(
                    &txt,
                    x,
                    y,
                    size,
                    macroquad::prelude::Color::new(r, g, b, 1.0),
                );
                Ok(Value::Null)
            }
            "gfx_load_font" => {
                let path = match args.first() {
                    Some(Value::Str(s)) => s.clone(),
                    _ => return Err("gfx_load_font() requires a file path string".to_string()),
                };
                let bytes = std::fs::read(&path)
                    .map_err(|e| format!("Failed to read font '{}': {}", path, e))?;
                let font = macroquad::prelude::load_ttf_font_from_bytes(&bytes)
                    .map_err(|e| format!("Failed to parse font '{}': {:?}", path, e))?;
                let id = GFX_FONTS.with(|f| {
                    let mut v = f.borrow_mut();
                    v.push(font);
                    v.len() - 1
                });
                Ok(Value::Int(id as i64))
            }
            "gfx_text_font" => {
                let val_f64 = |v: Option<&Value>, d: f64| match v {
                    Some(Value::Int(i)) => *i as f64,
                    Some(Value::Float(f)) => *f,
                    _ => d,
                };
                let id = match args.first() {
                    Some(Value::Int(i)) if *i >= 0 => *i as usize,
                    _ => return Err("gfx_text_font() requires a valid font id".to_string()),
                };
                let txt = args
                    .get(1)
                    .map(|v| v.to_display())
                    .unwrap_or_default();
                let x = val_f64(args.get(2), 0.0) as f32;
                let y = val_f64(args.get(3), 0.0) as f32;
                let size = val_f64(args.get(4), 20.0) as u16;
                let r = val_f64(args.get(5), 255.0) as f32 / 255.0;
                let g = val_f64(args.get(6), 255.0) as f32 / 255.0;
                let b = val_f64(args.get(7), 255.0) as f32 / 255.0;
                GFX_FONTS.with(|f| {
                    let v = f.borrow();
                    if let Some(font) = v.get(id) {
                        macroquad::prelude::draw_text_ex(
                            &txt,
                            x,
                            y,
                            macroquad::prelude::TextParams {
                                font: Some(font),
                                font_size: size,
                                color: macroquad::prelude::Color::new(r, g, b, 1.0),
                                ..Default::default()
                            },
                        );
                    }
                });
                Ok(Value::Null)
            }
            "gfx_load_texture" => {
                let path = match args.first() {
                    Some(Value::Str(s)) => s.clone(),
                    _ => return Err("gfx_load_texture() requires a file path string".to_string()),
                };
                let bytes = std::fs::read(&path)
                    .map_err(|e| format!("Failed to read texture '{}': {}", path, e))?;
                let tex = macroquad::prelude::Texture2D::from_file_with_format(&bytes, None);
                let id = GFX_TEXTURES.with(|t| {
                    let mut v = t.borrow_mut();
                    v.push(tex);
                    v.len() - 1
                });
                Ok(Value::Int(id as i64))
            }
            "gfx_draw_sprite" => {
                let val_f64 = |v: Option<&Value>, d: f64| match v {
                    Some(Value::Int(i)) => *i as f64,
                    Some(Value::Float(f)) => *f,
                    _ => d,
                };
                let id = match args.first() {
                    Some(Value::Int(i)) if *i >= 0 => *i as usize,
                    _ => return Err("gfx_draw_sprite() requires a valid texture id".to_string()),
                };
                let x = val_f64(args.get(1), 0.0) as f32;
                let y = val_f64(args.get(2), 0.0) as f32;
                let w = val_f64(args.get(3), 32.0) as f32;
                let h = val_f64(args.get(4), 32.0) as f32;
                let rot_deg = val_f64(args.get(5), 0.0) as f32;
                GFX_TEXTURES.with(|t| {
                    let v = t.borrow();
                    if let Some(tex) = v.get(id) {
                        macroquad::prelude::draw_texture_ex(
                            tex,
                            x,
                            y,
                            macroquad::prelude::WHITE,
                            macroquad::prelude::DrawTextureParams {
                                dest_size: Some(macroquad::prelude::vec2(w, h)),
                                rotation: rot_deg.to_radians(),
                                ..Default::default()
                            },
                        );
                    }
                });
                Ok(Value::Null)
            }
            "gfx_key_down" => {
                let k = match args.first() {
                    Some(Value::Str(s)) => s.to_ascii_uppercase(),
                    _ => return Ok(Value::Bool(false)),
                };
                use macroquad::prelude::{is_key_down, KeyCode};
                let kc = match k.as_str() {
                    "W" => Some(KeyCode::W),
                    "A" => Some(KeyCode::A),
                    "S" => Some(KeyCode::S),
                    "D" => Some(KeyCode::D),
                    "UP" => Some(KeyCode::Up),
                    "DOWN" => Some(KeyCode::Down),
                    "LEFT" => Some(KeyCode::Left),
                    "RIGHT" => Some(KeyCode::Right),
                    "SPACE" => Some(KeyCode::Space),
                    "ENTER" => Some(KeyCode::Enter),
                    "ESCAPE" | "ESC" => Some(KeyCode::Escape),
                    _ => None,
                };
                Ok(Value::Bool(kc.map(is_key_down).unwrap_or(false)))
            }
            "gfx_mouse_pos" => {
                let (mx, my) = macroquad::prelude::mouse_position();
                Ok(Value::List(Rc::new(RefCell::new(vec![
                    Value::Float(mx as f64),
                    Value::Float(my as f64),
                ]))))
            }
            "gfx_mouse_down" => Ok(Value::Bool(macroquad::prelude::is_mouse_button_down(
                macroquad::prelude::MouseButton::Left,
            ))),
            "gfx_touches" => {
                let ts = macroquad::prelude::touches();
                let list: Vec<Value> = ts
                    .into_iter()
                    .map(|t| {
                        Value::List(Rc::new(RefCell::new(vec![
                            Value::Int(t.id as i64),
                            Value::Float(t.position.x as f64),
                            Value::Float(t.position.y as f64),
                        ])))
                    })
                    .collect();
                Ok(Value::List(Rc::new(RefCell::new(list))))
            }
            "gfx_camera_3d" => {
                let val_f64 = |v: Option<&Value>, d: f64| match v {
                    Some(Value::Int(i)) => *i as f64,
                    Some(Value::Float(f)) => *f,
                    _ => d,
                };
                let px = val_f64(args.first(), 0.0) as f32;
                let py = val_f64(args.get(1), 5.0) as f32;
                let pz = val_f64(args.get(2), 10.0) as f32;
                let tx = val_f64(args.get(3), 0.0) as f32;
                let ty = val_f64(args.get(4), 0.0) as f32;
                let tz = val_f64(args.get(5), 0.0) as f32;
                macroquad::prelude::set_camera(&macroquad::prelude::Camera3D {
                    position: macroquad::prelude::vec3(px, py, pz),
                    target: macroquad::prelude::vec3(tx, ty, tz),
                    up: macroquad::prelude::vec3(0.0, 1.0, 0.0),
                    ..Default::default()
                });
                Ok(Value::Null)
            }
            "gfx_camera_2d" => {
                macroquad::prelude::set_default_camera();
                Ok(Value::Null)
            }
            "gfx_cube" => {
                let val_f64 = |v: Option<&Value>, d: f64| match v {
                    Some(Value::Int(i)) => *i as f64,
                    Some(Value::Float(f)) => *f,
                    _ => d,
                };
                let x = val_f64(args.first(), 0.0) as f32;
                let y = val_f64(args.get(1), 0.0) as f32;
                let z = val_f64(args.get(2), 0.0) as f32;
                let sx = val_f64(args.get(3), 1.0) as f32;
                let sy = val_f64(args.get(4), 1.0) as f32;
                let sz = val_f64(args.get(5), 1.0) as f32;
                let r = val_f64(args.get(6), 255.0) as f32 / 255.0;
                let g = val_f64(args.get(7), 255.0) as f32 / 255.0;
                let b = val_f64(args.get(8), 255.0) as f32 / 255.0;
                macroquad::prelude::draw_cube(
                    macroquad::prelude::vec3(x, y, z),
                    macroquad::prelude::vec3(sx, sy, sz),
                    None,
                    macroquad::prelude::Color::new(r, g, b, 1.0),
                );
                Ok(Value::Null)
            }
            "gfx_sphere" => {
                let val_f64 = |v: Option<&Value>, d: f64| match v {
                    Some(Value::Int(i)) => *i as f64,
                    Some(Value::Float(f)) => *f,
                    _ => d,
                };
                let x = val_f64(args.first(), 0.0) as f32;
                let y = val_f64(args.get(1), 0.0) as f32;
                let z = val_f64(args.get(2), 0.0) as f32;
                let rad = val_f64(args.get(3), 1.0) as f32;
                let r = val_f64(args.get(4), 255.0) as f32 / 255.0;
                let g = val_f64(args.get(5), 255.0) as f32 / 255.0;
                let b = val_f64(args.get(6), 255.0) as f32 / 255.0;
                macroquad::prelude::draw_sphere(
                    macroquad::prelude::vec3(x, y, z),
                    rad,
                    None,
                    macroquad::prelude::Color::new(r, g, b, 1.0),
                );
                Ok(Value::Null)
            }
            "gfx_grid_3d" => {
                let slices = args.first().and_then(|v| match v {
                    Value::Int(i) => Some(*i as u32),
                    _ => None,
                }).unwrap_or(20);
                let spacing = args.get(1).and_then(|v| match v {
                    Value::Int(i) => Some(*i as f32),
                    Value::Float(f) => Some(*f as f32),
                    _ => None,
                }).unwrap_or(1.0);
                macroquad::prelude::draw_grid(
                    slices,
                    spacing,
                    macroquad::prelude::GRAY,
                    macroquad::prelude::DARKGRAY,
                );
                Ok(Value::Null)
            }
            "gfx_load_obj" => {
                let path = match args.first() {
                    Some(Value::Str(s)) => s.clone(),
                    _ => return Err("gfx_load_obj() requires a file path string".to_string()),
                };
                let content = std::fs::read_to_string(&path)
                    .map_err(|e| format!("Failed to read OBJ '{}': {}", path, e))?;
                let mut positions: Vec<macroquad::prelude::Vec3> = Vec::new();
                let mut vertices: Vec<macroquad::prelude::Vertex> = Vec::new();
                let mut indices: Vec<u16> = Vec::new();
                for line in content.lines() {
                    let parts: Vec<&str> = line.split_whitespace().collect();
                    if parts.first() == Some(&"v") && parts.len() >= 4 {
                        let x: f32 = parts[1].parse().unwrap_or(0.0);
                        let y: f32 = parts[2].parse().unwrap_or(0.0);
                        let z: f32 = parts[3].parse().unwrap_or(0.0);
                        positions.push(macroquad::prelude::vec3(x, y, z));
                    } else if parts.first() == Some(&"f") && parts.len() >= 4 {
                        let mut face_idx = Vec::new();
                        for p in &parts[1..] {
                            let vi_str = p.split('/').next().unwrap_or("1");
                            if let Ok(vi) = vi_str.parse::<usize>() {
                                if vi >= 1 && vi <= positions.len() {
                                    let idx = vertices.len() as u16;
                                    vertices.push(macroquad::prelude::Vertex {
                                        position: positions[vi - 1],
                                        uv: macroquad::prelude::vec2(0.0, 0.0),
                                        color: [255, 255, 255, 255],
                                        normal: macroquad::prelude::vec4(0.0, 1.0, 0.0, 0.0),
                                    });
                                    face_idx.push(idx);
                                }
                            }
                        }
                        for k in 1..face_idx.len().saturating_sub(1) {
                            indices.push(face_idx[0]);
                            indices.push(face_idx[k]);
                            indices.push(face_idx[k + 1]);
                        }
                    }
                }
                let mesh = macroquad::prelude::Mesh {
                    vertices,
                    indices,
                    texture: None,
                };
                let id = GFX_MODELS.with(|m| {
                    let mut v = m.borrow_mut();
                    v.push(mesh);
                    v.len() - 1
                });
                Ok(Value::Int(id as i64))
            }
            "gfx_draw_model" => {
                let val_f64 = |v: Option<&Value>, d: f64| match v {
                    Some(Value::Int(i)) => *i as f64,
                    Some(Value::Float(f)) => *f,
                    _ => d,
                };
                let id = match args.first() {
                    Some(Value::Int(i)) if *i >= 0 => *i as usize,
                    _ => return Err("gfx_draw_model() requires a valid model id".to_string()),
                };
                let x = val_f64(args.get(1), 0.0) as f32;
                let y = val_f64(args.get(2), 0.0) as f32;
                let z = val_f64(args.get(3), 0.0) as f32;
                let scale = val_f64(args.get(4), 1.0) as f32;
                let r = (val_f64(args.get(5), 255.0) as u8);
                let g = (val_f64(args.get(6), 255.0) as u8);
                let b = (val_f64(args.get(7), 255.0) as u8);
                GFX_MODELS.with(|m| {
                    let v = m.borrow();
                    if let Some(mesh) = v.get(id) {
                        let transformed = macroquad::prelude::Mesh {
                            vertices: mesh
                                .vertices
                                .iter()
                                .map(|vx| macroquad::prelude::Vertex {
                                    position: macroquad::prelude::vec3(
                                        vx.position.x * scale + x,
                                        vx.position.y * scale + y,
                                        vx.position.z * scale + z,
                                    ),
                                    uv: vx.uv,
                                    color: [r, g, b, 255],
                                    normal: vx.normal,
                                })
                                .collect(),
                            indices: mesh.indices.clone(),
                            texture: None,
                        };
                        macroquad::prelude::draw_mesh(&transformed);
                    }
                });
                Ok(Value::Null)
            }
            "net_udp_bind" => {
                let addr = match args.first() {
                    Some(Value::Str(s)) => s.clone(),
                    _ => return Err("net_udp_bind() requires an address string".to_string()),
                };
                let sock = std::net::UdpSocket::bind(&addr)
                    .map_err(|e| format!("Failed to bind UDP '{}': {}", addr, e))?;
                let _ = sock.set_nonblocking(true);
                let id = NET_SOCKETS.with(|s| {
                    let mut v = s.borrow_mut();
                    v.push(sock);
                    v.len() - 1
                });
                Ok(Value::Int(id as i64))
            }
            "net_udp_send" => {
                let id = match args.first() {
                    Some(Value::Int(i)) if *i >= 0 => *i as usize,
                    _ => return Err("net_udp_send() requires a socket id".to_string()),
                };
                let addr = match args.get(1) {
                    Some(Value::Str(s)) => s.clone(),
                    _ => return Err("net_udp_send() requires a target address".to_string()),
                };
                let msg = args.get(2).map(|v| v.to_display()).unwrap_or_default();
                NET_SOCKETS.with(|s| {
                    let v = s.borrow();
                    if let Some(sock) = v.get(id) {
                        let _ = sock.send_to(msg.as_bytes(), &addr);
                    }
                });
                Ok(Value::Null)
            }
            "net_udp_recv" => {
                let id = match args.first() {
                    Some(Value::Int(i)) if *i >= 0 => *i as usize,
                    _ => return Err("net_udp_recv() requires a socket id".to_string()),
                };
                let mut buf = [0u8; 2048];
                let res = NET_SOCKETS.with(|s| {
                    let v = s.borrow();
                    if let Some(sock) = v.get(id) {
                        if let Ok((n, src)) = sock.recv_from(&mut buf) {
                            let text = String::from_utf8_lossy(&buf[..n]).to_string();
                            return Some((text, src.to_string()));
                        }
                    }
                    None
                });
                match res {
                    Some((text, src)) => Ok(Value::List(Rc::new(RefCell::new(vec![
                        Value::Str(text),
                        Value::Str(src),
                    ])))),
                    None => Ok(Value::Null),
                }
            }
            "sfx_load" => {
                let path = match args.first() {
                    Some(Value::Str(s)) => s.clone(),
                    _ => return Err("sfx_load() requires a file path string".to_string()),
                };
                let bytes = std::fs::read(&path)
                    .map_err(|e| format!("Failed to read audio '{}': {}", path, e))?;
                let mut fut = std::pin::pin!(macroquad::audio::load_sound_from_bytes(&bytes));
                let waker = std::task::Waker::noop();
                let mut cx = std::task::Context::from_waker(&waker);
                let sound = match fut.as_mut().poll(&mut cx) {
                    std::task::Poll::Ready(Ok(s)) => s,
                    std::task::Poll::Ready(Err(e)) => {
                        return Err(format!("Failed to decode audio '{}': {:?}", path, e))
                    }
                    std::task::Poll::Pending => {
                        return Err(format!("Audio loading pending for '{}'", path))
                    }
                };
                let id = SFX_SOUNDS.with(|s| {
                    let mut v = s.borrow_mut();
                    v.push(sound);
                    v.len() - 1
                });
                Ok(Value::Int(id as i64))
            }
            "sfx_play" => {
                let id = match args.first() {
                    Some(Value::Int(i)) if *i >= 0 => *i as usize,
                    _ => return Err("sfx_play() requires a valid sound id".to_string()),
                };
                let looped = matches!(args.get(1), Some(Value::Bool(true)));
                SFX_SOUNDS.with(|s| {
                    let v = s.borrow();
                    if let Some(sound) = v.get(id) {
                        macroquad::audio::play_sound(
                            sound,
                            macroquad::audio::PlaySoundParams {
                                looped,
                                volume: 1.0,
                            },
                        );
                    }
                });
                Ok(Value::Null)
            }
            "gfx_run" => {
                let val_f64 = |v: Option<&Value>, d: f64| match v {
                    Some(Value::Int(i)) => *i as f64,
                    Some(Value::Float(f)) => *f,
                    _ => d,
                };
                let w = val_f64(args.first(), 800.0) as i32;
                let h = val_f64(args.get(1), 600.0) as i32;
                let title = args
                    .get(2)
                    .map(|v| v.to_display())
                    .unwrap_or_else(|| "Vyom Game".to_string());
                let update_fn = match args.get(3) {
                    Some(Value::Function(f)) => f.clone(),
                    _ => return Err("gfx_run() requires a function".to_string()),
                };
                let mut loop_vm = VM::new();
                std::mem::swap(&mut loop_vm, self);
                let conf = macroquad::prelude::Conf {
                    window_title: title,
                    window_width: w,
                    window_height: h,
                    ..Default::default()
                };
                macroquad::Window::from_config(conf, async move {
                    loop {
                        let dt = macroquad::prelude::get_frame_time() as f64;
                        if let Err(e) = loop_vm.call_function(&update_fn, vec![Value::Float(dt)]) {
                            eprintln!("Game error: {}", e);
                            break;
                        }
                        macroquad::prelude::next_frame().await;
                    }
                });
                Ok(Value::Null)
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
        self.call_stack.push(code.name.clone());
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
                            (Value::Int(x), Value::Int(y)) => Value::Int(
                                x.checked_add(y)
                                    .ok_or_else(|| "integer overflow".to_string())?,
                            ),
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
                            (Value::Int(x), Value::Int(y)) => Value::Int(
                                x.checked_sub(y)
                                    .ok_or_else(|| "integer overflow".to_string())?,
                            ),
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
                            (Value::Int(x), Value::Int(y)) => Value::Int(
                                x.checked_mul(y)
                                    .ok_or_else(|| "integer overflow".to_string())?,
                            ),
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
                            (Value::Int(x), Value::Int(y)) => {
                                if y == 0 {
                                    return Err("modulo by zero".to_string());
                                }
                                Value::Int(
                                    x.checked_rem(y)
                                        .ok_or_else(|| "integer overflow".to_string())?,
                                )
                            }
                            (Value::Float(x), Value::Float(y)) => {
                                if y == 0.0 {
                                    return Err("modulo by zero".to_string());
                                }
                                Value::Float(x % y)
                            }
                            (Value::Int(x), Value::Float(y)) => {
                                if y == 0.0 {
                                    return Err("modulo by zero".to_string());
                                }
                                Value::Float((x as f64) % y)
                            }
                            (Value::Float(x), Value::Int(y)) => {
                                if y == 0 {
                                    return Err("modulo by zero".to_string());
                                }
                                Value::Float(x % (y as f64))
                            }
                            _ => return Err("Unsupported '%' operands".to_string()),
                        };
                        self.stack.push(res);
                    }
                    Op::Negate => {
                        let v = self.stack.pop().unwrap();
                        match v {
                            Value::Int(i) => self.stack.push(Value::Int(
                                i.checked_neg()
                                    .ok_or_else(|| "integer overflow".to_string())?,
                            )),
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
                                let b = l.borrow();
                                if i < 0 || (i as usize) >= b.len() {
                                    return Err(format!("List index {} out of bounds (len {})", i, b.len()));
                                }
                                b[i as usize].clone()
                            }
                            (Value::Tuple(t), Value::Int(i)) => {
                                if i < 0 || (i as usize) >= t.len() {
                                    return Err(format!("Tuple index {} out of bounds (len {})", i, t.len()));
                                }
                                t[i as usize].clone()
                            }
                            (Value::Array(a), Value::Int(i)) => {
                                let b = a.borrow();
                                if i < 0 || (i as usize) >= b.len() {
                                    return Err(format!("Array index {} out of bounds (len {})", i, b.len()));
                                }
                                b[i as usize].clone()
                            }
                            (Value::Str(s), Value::Int(i)) => {
                                let chars: Vec<char> = s.chars().collect();
                                if i < 0 || (i as usize) >= chars.len() {
                                    return Err(format!("String index {} out of bounds (len {})", i, chars.len()));
                                }
                                Value::Str(chars[i as usize].to_string())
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
                                let mut b = l.borrow_mut();
                                if i < 0 || (i as usize) >= b.len() {
                                    return Err(format!("List index {} out of bounds (len {})", i, b.len()));
                                }
                                b[i as usize] = val.clone();
                            }
                            (Value::Array(a), Value::Int(i)) => {
                                let mut b = a.borrow_mut();
                                if i < 0 || (i as usize) >= b.len() {
                                    return Err(format!("Array index {} out of bounds (len {})", i, b.len()));
                                }
                                b[i as usize] = val.clone();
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
                                if let Some((vis, owner, _)) = inst.class.find_field_meta(name) {
                                    self.check_visibility(vis, &owner, name)?;
                                }
                                if let Some(v) = inst.fields.borrow().get(name).cloned() {
                                    self.stack.push(v);
                                } else if let Some(m) = inst.class.find_method(name) {
                                    self.check_visibility(m.visibility, &m.owner, name)?;
                                    self.stack.push(Value::BoundMethod(inst.clone(), m.func, m.owner));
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
                                if let Some((vis, owner, is_const)) = inst.class.find_field_meta(name) {
                                    self.check_visibility(vis, &owner, name)?;
                                    if is_const && inst.fields.borrow().contains_key(name) {
                                        // Allow setting inside `init`, block reassignment if already initialized?
                                        // Actually block reassignment of `const` instance fields from outside `init`
                                        let in_init = self
                                            .call_stack
                                            .last()
                                            .map(|s| {
                                                s == &format!("{}.init", owner)
                                                    || s == &format!("{}.init", inst.class.name)
                                            })
                                            .unwrap_or(false);
                                        if !in_init {
                                            return Err(format!("Attempt to assign to constant field '{}.{}'", owner, name));
                                        }
                                    }
                                }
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
                            Value::BoundMethod(inst, f, owner) => {
                                let mut full_args = Vec::with_capacity(args.len() + 1);
                                full_args.push(Value::Instance(inst));
                                full_args.extend(args);
                                self.class_stack.push(owner);
                                let res = self.call_function(&f, full_args);
                                self.class_stack.pop();
                                res?
                            }
                            Value::Class(cls) => {
                                if cls.is_abstract {
                                    return Err(format!("Cannot instantiate abstract class '{}'", cls.name));
                                }
                                let mut fields_map = HashMap::new();
                                cls.init_instance_fields(&mut fields_map);
                                let inst = Rc::new(InstanceObj {
                                    class: cls.clone(),
                                    fields: RefCell::new(fields_map),
                                });
                                if let Some(init_m) = cls.find_method("init") {
                                    self.check_visibility(init_m.visibility, &init_m.owner, "init")?;
                                    let mut full_args = Vec::with_capacity(args.len() + 1);
                                    full_args.push(Value::Instance(inst.clone()));
                                    full_args.extend(args);
                                    self.class_stack.push(init_m.owner.clone());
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
                        let step_v = locals[*step_idx].clone();
                        match (&mut locals[*cur_idx], step_v) {
                            (Value::Int(c), Value::Int(s)) => *c += s,
                            (Value::Float(c), Value::Float(s)) => *c += s,
                            (Value::Int(c), Value::Float(s)) => {
                                locals[*cur_idx] = Value::Float((*c as f64) + s);
                            }
                            (Value::Float(c), Value::Int(s)) => *c += s as f64,
                            _ => return Err("Failed to increment loop variable".to_string()),
                        }
                    }
                    Op::IncLocal(idx) => {
                        match &mut locals[*idx] {
                            Value::Int(c) => *c += 1,
                            Value::Float(c) => *c += 1.0,
                            _ => return Err("Increment expects a number".to_string()),
                        }
                    }
                    Op::Import(rel_path) => {
                        let resolved = self.base_dir.join(rel_path);
                        let canonical = std::fs::canonicalize(&resolved).unwrap_or_else(|_| resolved.clone());
                        if !self.loaded_modules.contains(&canonical) {
                            self.loaded_modules.insert(canonical.clone());
                            let src = std::fs::read_to_string(&canonical)
                                .map_err(|e| format!("Failed to import '{}': {}", rel_path, e))?;
                            let tokens = Lexer::new(&src).lex()?;
                            let ast = Parser::new(tokens).parse()?;
                            TypeChecker::new().check(&ast)?;
                            let mod_code = Compiler::compile_module(&ast, rel_path)?;
                            let prev_dir = self.base_dir.clone();
                            if let Some(parent) = canonical.parent() {
                                self.base_dir = parent.to_path_buf();
                            }
                            let res = self.run_code(&mod_code);
                            self.base_dir = prev_dir;
                            res?;
                        }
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
                    Op::Line(ln) => {
                        if self.debug.is_some() {
                            self.on_debug_line(*ln, code, &locals)?;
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
                        let ni = spec.instance_fields.len();
                        let istart = self.stack.len() - ni;
                        let inst_vals: Vec<Value> = self.stack.drain(istart..).collect();
                        let mut instance_fields = Vec::with_capacity(ni);
                        for ((fname, is_const, vis), val) in spec.instance_fields.iter().zip(inst_vals.into_iter()) {
                            instance_fields.push((fname.clone(), val, *is_const, *vis));
                        }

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
                            instance_fields,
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
                        self.stack.push(Value::BoundMethod(inst, m.func, m.owner));
                    }
                }
                Ok(None)
            })();

            match step_res {
                Ok(Some(usize::MAX)) => {
                    let res = self.stack.pop().unwrap_or(Value::Null);
                    self.stack.truncate(base_stack_len);
                    self.call_stack.pop();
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
                        if self.last_trace.is_empty() {
                            self.last_trace = self.call_stack.clone();
                        }
                        self.call_stack.pop();
                        self.stack.truncate(base_stack_len);
                        return Err(err);
                    }
                }
            }
        }

        self.call_stack.pop();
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
        Value::Function(_) | Value::BoundMethod(_, _, _) | Value::Builtin(_) => "function",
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
            "function" | "fn" => matches!(val, Value::Function(_) | Value::BoundMethod(_, _, _) | Value::Builtin(_)),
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

fn json_escape_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn value_to_json(v: &Value) -> String {
    match v {
        Value::Null => "null".to_string(),
        Value::Bool(b) => if *b { "true" } else { "false" }.to_string(),
        Value::Int(i) => i.to_string(),
        Value::Float(f) => f.to_string(),
        Value::Str(s) => json_escape_str(s),
        Value::List(l) => {
            let parts: Vec<String> = l.borrow().iter().map(value_to_json).collect();
            format!("[{}]", parts.join(","))
        }
        Value::Tuple(t) => {
            let parts: Vec<String> = t.iter().map(value_to_json).collect();
            format!("[{}]", parts.join(","))
        }
        Value::Dict(d) => {
            let parts: Vec<String> = d
                .borrow()
                .iter()
                .map(|(k, val)| format!("{}:{}", json_escape_str(k), value_to_json(val)))
                .collect();
            format!("{{{}}}", parts.join(","))
        }
        other => json_escape_str(&other.to_display()),
    }
}

fn parse_json_value(s: &str) -> Result<Value, String> {
    let chars: Vec<char> = s.chars().collect();
    let mut pos = 0usize;
    fn skip_ws(c: &[char], p: &mut usize) {
        while *p < c.len() && c[*p].is_whitespace() {
            *p += 1;
        }
    }
    fn parse_str(c: &[char], p: &mut usize) -> Result<String, String> {
        if *p >= c.len() || c[*p] != '"' {
            return Err("Expected '\"' in JSON string".to_string());
        }
        *p += 1;
        let mut out = String::new();
        while *p < c.len() {
            let ch = c[*p];
            *p += 1;
            if ch == '"' {
                return Ok(out);
            }
            if ch == '\\' {
                if *p >= c.len() {
                    return Err("Unterminated escape in JSON".to_string());
                }
                let esc = c[*p];
                *p += 1;
                match esc {
                    '"' => out.push('"'),
                    '\\' => out.push('\\'),
                    '/' => out.push('/'),
                    'n' => out.push('\n'),
                    'r' => out.push('\r'),
                    't' => out.push('\t'),
                    other => out.push(other),
                }
            } else {
                out.push(ch);
            }
        }
        Err("Unterminated JSON string".to_string())
    }
    fn parse_val(c: &[char], p: &mut usize) -> Result<Value, String> {
        skip_ws(c, p);
        if *p >= c.len() {
            return Err("Unexpected end of JSON".to_string());
        }
        match c[*p] {
            '"' => Ok(Value::Str(parse_str(c, p)?)),
            '{' => {
                *p += 1;
                skip_ws(c, p);
                let mut map = HashMap::new();
                if *p < c.len() && c[*p] == '}' {
                    *p += 1;
                    return Ok(Value::Dict(Rc::new(RefCell::new(map))));
                }
                loop {
                    skip_ws(c, p);
                    let key = parse_str(c, p)?;
                    skip_ws(c, p);
                    if *p >= c.len() || c[*p] != ':' {
                        return Err("Expected ':' in JSON object".to_string());
                    }
                    *p += 1;
                    let val = parse_val(c, p)?;
                    map.insert(key, val);
                    skip_ws(c, p);
                    if *p < c.len() && c[*p] == ',' {
                        *p += 1;
                        continue;
                    }
                    if *p < c.len() && c[*p] == '}' {
                        *p += 1;
                        break;
                    }
                    return Err("Expected ',' or '}' in JSON object".to_string());
                }
                Ok(Value::Dict(Rc::new(RefCell::new(map))))
            }
            '[' => {
                *p += 1;
                skip_ws(c, p);
                let mut items = Vec::new();
                if *p < c.len() && c[*p] == ']' {
                    *p += 1;
                    return Ok(Value::List(Rc::new(RefCell::new(items))));
                }
                loop {
                    items.push(parse_val(c, p)?);
                    skip_ws(c, p);
                    if *p < c.len() && c[*p] == ',' {
                        *p += 1;
                        continue;
                    }
                    if *p < c.len() && c[*p] == ']' {
                        *p += 1;
                        break;
                    }
                    return Err("Expected ',' or ']' in JSON array".to_string());
                }
                Ok(Value::List(Rc::new(RefCell::new(items))))
            }
            't' if c[*p..].starts_with(&['t', 'r', 'u', 'e']) => {
                *p += 4;
                Ok(Value::Bool(true))
            }
            'f' if c[*p..].starts_with(&['f', 'a', 'l', 's', 'e']) => {
                *p += 5;
                Ok(Value::Bool(false))
            }
            'n' if c[*p..].starts_with(&['n', 'u', 'l', 'l']) => {
                *p += 4;
                Ok(Value::Null)
            }
            ch if ch == '-' || ch.is_ascii_digit() => {
                let start = *p;
                if c[*p] == '-' {
                    *p += 1;
                }
                let mut is_float = false;
                while *p < c.len() && (c[*p].is_ascii_digit() || c[*p] == '.') {
                    if c[*p] == '.' {
                        is_float = true;
                    }
                    *p += 1;
                }
                let num_str: String = c[start..*p].iter().collect();
                if is_float {
                    num_str
                        .parse::<f64>()
                        .map(Value::Float)
                        .map_err(|_| format!("Invalid JSON float: {}", num_str))
                } else {
                    num_str
                        .parse::<i64>()
                        .map(Value::Int)
                        .map_err(|_| format!("Invalid JSON int: {}", num_str))
                }
            }
            other => Err(format!("Unexpected char '{}' in JSON", other)),
        }
    }
    let val = parse_val(&chars, &mut pos)?;
    skip_ws(&chars, &mut pos);
    if pos != chars.len() {
        return Err("Trailing characters after JSON value".to_string());
    }
    Ok(val)
}
