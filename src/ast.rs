use std::collections::HashMap;
use crate::lexer::LiteralVal;

#[derive(Debug, Clone)]
pub enum Expr {
    Literal(LiteralVal, Option<bool>), // bool Some(true/false) for bools, None otherwise
    Variable(String),
    Binary {
        left: Box<Expr>,
        op: String,
        right: Box<Expr>,
    },
    Unary {
        op: String,
        operand: Box<Expr>,
    },
    Grouping(Box<Expr>),
    ListLiteral(Vec<Expr>),
    TupleLiteral(Vec<Expr>),
    DictLiteral(Vec<(Expr, Expr)>),
    SetLiteral(Vec<Expr>),
    ArrayLiteral(Box<Expr>),
    Subscript {
        base: Box<Expr>,
        index: Box<Expr>,
    },
    Call {
        callee: Box<Expr>,
        arguments: Vec<Expr>,
    },
    Member {
        base: Box<Expr>,
        name: String,
    },
    FunctionExpr {
        params: Vec<String>,
        param_types: HashMap<String, String>,
        return_type: Option<String>,
        body: Vec<Stmt>,
    },
    Assign {
        target: Box<Expr>,
        value: Box<Expr>,
    },
    MatchExpr {
        value: Box<Expr>,
        arms: Vec<CaseArm>,
    },
    IsPattern {
        expr: Box<Expr>,
        pattern: Pattern,
    },
    SuperMember {
        method: String,
    },
}

#[derive(Debug, Clone)]
pub enum Stmt {
    ExprStmt(Expr),
    LetStmt {
        name: String,
        initializer: Option<Expr>,
        is_const: bool,
        type_ann: Option<String>,
    },
    PrintStmt(Expr),
    BlockStmt(Vec<Stmt>),
    IfStmt {
        condition: Expr,
        then_branch: Box<Stmt>,
        else_branch: Option<Box<Stmt>>,
    },
    WhileStmt {
        condition: Expr,
        body: Box<Stmt>,
    },
    ForStmt {
        name: String,
        start: Expr,
        end: Expr,
        step: Option<Expr>,
        body: Vec<Stmt>,
    },
    LoopStmt(Vec<Stmt>),
    BreakStmt,
    FunctionStmt {
        name: String,
        params: Vec<String>,
        param_types: HashMap<String, String>,
        return_type: Option<String>,
        body: Vec<Stmt>,
    },
    ReturnStmt(Option<Expr>),
    ThrowStmt(Expr),
    TryCatchStmt {
        try_block: Vec<Stmt>,
        catch_name: String,
        catch_block: Vec<Stmt>,
    },
    MatchStmt {
        value: Expr,
        arms: Vec<CaseArm>,
    },
    ClassStmt {
        name: String,
        superclass: Option<String>,
        interfaces: Vec<String>,
        is_abstract: bool,
        static_fields: Vec<ClassField>,
        instance_fields: Vec<ClassField>,
        methods: Vec<ClassMethod>,
    },
    InterfaceStmt {
        name: String,
        methods: Vec<InterfaceMethod>,
    },
    ImportStmt(String),
    Line(usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Visibility {
    Public,
    Private,
    Protected,
}

#[derive(Debug, Clone)]
pub struct ClassField {
    pub name: String,
    pub initializer: Option<Expr>,
    pub is_const: bool,
    pub visibility: Visibility,
}

#[derive(Debug, Clone)]
pub struct InterfaceMethod {
    pub name: String,
    pub params: Vec<String>,
    pub return_type: Option<String>,
}

#[derive(Debug, Clone)]
pub struct ClassMethod {
    pub name: String,
    pub params: Vec<String>,
    pub param_types: HashMap<String, String>,
    pub return_type: Option<String>,
    pub body: Vec<Stmt>,
    pub is_static: bool,
    pub is_abstract: bool,
    pub visibility: Visibility,
}

#[derive(Debug, Clone)]
pub struct CaseArm {
    pub pattern: Pattern,
    pub guard: Option<Expr>,
    pub body: Vec<Stmt>,
}

#[derive(Debug, Clone)]
pub enum Pattern {
    Wildcard,
    Literal(LiteralVal, Option<bool>),
    Variable(String),
    Type(String),
    List(Vec<Pattern>),
    Tuple(Vec<Pattern>),
    Dict(Vec<(String, Pattern)>),
    Or(Vec<Pattern>),
}
