use std::collections::HashMap;
use crate::ast::{
    CaseArm, ClassField, ClassMethod, Expr, InterfaceMethod, Pattern, Stmt, Visibility,
};
use crate::lexer::{LiteralVal, Token, TokenType};

pub struct Parser {
    tokens: Vec<Token>,
    current: usize,
}

impl Parser {
    pub fn new(tokens: Vec<Token>) -> Self {
        Self { tokens, current: 0 }
    }

    pub fn parse(mut self) -> Result<Vec<Stmt>, String> {
        if self.tokens.is_empty() {
            return Ok(Vec::new());
        }
        let mut stmts = Vec::new();
        while !self.is_at_end() {
            stmts.push(Stmt::Line(self.peek().lineno));
            stmts.push(self.declaration()?);
        }
        Ok(stmts)
    }

    fn is_at_end(&self) -> bool {
        self.peek().ty == TokenType::Eof
    }

    fn peek(&self) -> &Token {
        &self.tokens[self.current]
    }

    fn previous(&self) -> &Token {
        &self.tokens[self.current - 1]
    }

    fn advance(&mut self) -> &Token {
        if !self.is_at_end() {
            self.current += 1;
        }
        self.previous()
    }

    fn check(&self, ty: &TokenType) -> bool {
        !self.is_at_end() && &self.peek().ty == ty
    }

    fn match_tok(&mut self, ty: TokenType) -> bool {
        if self.check(&ty) {
            self.advance();
            true
        } else {
            false
        }
    }

    fn consume(&mut self, ty: TokenType, msg: &str) -> Result<&Token, String> {
        if self.check(&ty) {
            Ok(self.advance())
        } else if ty == TokenType::Semi && self.current > 0 {
            let prev = self.previous();
            Err(format!(
                "{} at line {}, col {}",
                msg,
                prev.lineno,
                prev.col + prev.lexeme.chars().count()
            ))
        } else {
            Err(format!(
                "{} at line {}, col {}",
                msg,
                self.peek().lineno,
                self.peek().col
            ))
        }
    }

    fn consume_ident_or_kw(&mut self, msg: &str) -> Result<String, String> {
        if matches!(self.peek().ty, TokenType::Ident | TokenType::Set) {
            Ok(self.advance().lexeme.clone())
        } else {
            Err(format!("{} at line {}", msg, self.peek().lineno))
        }
    }

    fn parse_optional_type_annotation(&mut self) -> Result<Option<String>, String> {
        if self.match_tok(TokenType::Colon) {
            return Ok(Some(self.parse_type_expr()?));
        }
        Ok(None)
    }

    fn parse_type_expr(&mut self) -> Result<String, String> {
        let mut parts = Vec::new();
        loop {
            if matches!(
                self.peek().ty,
                TokenType::Ident | TokenType::Set | TokenType::Array | TokenType::TypeKeyword
            ) {
                let mut part = self.advance().lexeme.clone();
                if self.match_tok(TokenType::LBracket) {
                    part.push('[');
                    let mut depth = 1usize;
                    while !self.is_at_end() && depth > 0 {
                        if self.match_tok(TokenType::LBracket) {
                            depth += 1;
                            part.push('[');
                        } else if self.match_tok(TokenType::RBracket) {
                            depth -= 1;
                            part.push(']');
                        } else {
                            part.push_str(&self.advance().lexeme);
                        }
                    }
                    if depth > 0 {
                        return Err(format!("[line {}] Unterminated '[' in type annotation.", self.peek().lineno));
                    }
                }
                parts.push(part);
            } else {
                return Err(format!("[line {}] Expect type name.", self.peek().lineno));
            }
            if !self.match_tok(TokenType::Pipe) {
                break;
            }
        }
        Ok(parts.join("|"))
    }

    fn declaration(&mut self) -> Result<Stmt, String> {
        if self.match_tok(TokenType::Import) {
            let tok = self.consume(TokenType::String, "Expect module path string after 'import'")?.clone();
            self.consume(TokenType::Semi, "Expect ';' after import statement")?;
            let path = match tok.literal {
                LiteralVal::Str(s) => s,
                _ => String::new(),
            };
            return Ok(Stmt::ImportStmt(path));
        }
        if self.match_tok(TokenType::Interface) {
            return self.interface_decl();
        }
        if self.match_tok(TokenType::Abstract) {
            self.consume(TokenType::Class, "Expect 'class' after 'abstract'")?;
            return self.class_decl(true);
        }
        if self.match_tok(TokenType::Class) {
            return self.class_decl(false);
        }
        if self.match_tok(TokenType::Function) {
            return self.function_decl();
        }
        if self.match_tok(TokenType::Const) {
            return self.var_decl(true);
        }
        if self.match_tok(TokenType::Var) || self.match_tok(TokenType::Set) {
            return self.var_decl(false);
        }
        self.statement()
    }

    fn interface_decl(&mut self) -> Result<Stmt, String> {
        let name = self.consume_ident_or_kw("Expect interface name")?;
        self.consume(TokenType::LBrace, "Expect '{' before interface body")?;
        let mut methods = Vec::new();
        while !self.check(&TokenType::RBrace) && !self.is_at_end() {
            self.consume(TokenType::Function, "Expect 'fn' in interface")?;
            let mname = self.consume_ident_or_kw("Expect method name")?;
            self.consume(TokenType::LParen, "Expect '(' after method name")?;
            let mut params = Vec::new();
            if !self.check(&TokenType::RParen) {
                loop {
                    let pname = self.consume_ident_or_kw("Expect parameter name")?;
                    let _ = self.parse_optional_type_annotation()?;
                    params.push(pname);
                    if !self.match_tok(TokenType::Comma) {
                        break;
                    }
                }
            }
            self.consume(TokenType::RParen, "Expect ')' after parameters")?;
            let return_type = self.parse_optional_type_annotation()?;
            self.consume(TokenType::Semi, "Expect ';' after interface method signature")?;
            methods.push(InterfaceMethod {
                name: mname,
                params,
                return_type,
            });
        }
        self.consume(TokenType::RBrace, "Expect '}' after interface body")?;
        Ok(Stmt::InterfaceStmt { name, methods })
    }

    fn class_decl(&mut self, is_abstract: bool) -> Result<Stmt, String> {
        let name = self.consume_ident_or_kw("Expect class name")?;
        let superclass = if self.match_tok(TokenType::Extends) {
            Some(self.consume_ident_or_kw("Expect superclass name after 'extends'")?)
        } else {
            None
        };
        let mut interfaces = Vec::new();
        if self.match_tok(TokenType::Implements) {
            loop {
                interfaces.push(self.consume_ident_or_kw("Expect interface name")?);
                if !self.match_tok(TokenType::Comma) {
                    break;
                }
            }
        }
        self.consume(TokenType::LBrace, "Expect '{' before class body")?;
        let mut static_fields = Vec::new();
        let mut instance_fields = Vec::new();
        let mut methods = Vec::new();
        while !self.check(&TokenType::RBrace) && !self.is_at_end() {
            let visibility = if self.match_tok(TokenType::Private) {
                Visibility::Private
            } else if self.match_tok(TokenType::Protected) {
                Visibility::Protected
            } else {
                let _ = self.match_tok(TokenType::Public);
                Visibility::Public
            };

            let is_static = self.match_tok(TokenType::Static);
            let method_abstract = self.match_tok(TokenType::Abstract);

            if self.match_tok(TokenType::Var) || self.match_tok(TokenType::Const) {
                let is_const = self.previous().ty == TokenType::Const;
                let fname = self.consume_ident_or_kw("Expect field name")?;
                let _ = self.parse_optional_type_annotation()?;
                let initializer = if self.match_tok(TokenType::Eq) {
                    Some(self.expression()?)
                } else {
                    None
                };
                self.consume(TokenType::Semi, "Expect ';' after class field declaration")?;
                let field = ClassField {
                    name: fname,
                    initializer,
                    is_const,
                    visibility,
                };
                if is_static {
                    static_fields.push(field);
                } else {
                    instance_fields.push(field);
                }
                continue;
            }

            self.consume(TokenType::Function, "Expect 'fn' before method declaration")?;
            let mname = self.consume_ident_or_kw("Expect method name")?;
            self.consume(TokenType::LParen, "Expect '(' after method name")?;
            let mut params = Vec::new();
            let mut param_types = HashMap::new();
            if !self.check(&TokenType::RParen) {
                loop {
                    let pname = self.consume_ident_or_kw("Expect parameter name")?;
                    if let Some(t) = self.parse_optional_type_annotation()? {
                        param_types.insert(pname.clone(), t);
                    }
                    params.push(pname);
                    if !self.match_tok(TokenType::Comma) {
                        break;
                    }
                }
            }
            self.consume(TokenType::RParen, "Expect ')' after method parameters")?;
            let return_type = self.parse_optional_type_annotation()?;
            let body = if method_abstract {
                if !is_abstract {
                    return Err(format!("Abstract method '{}' in non-abstract class '{}'", mname, name));
                }
                self.consume(TokenType::Semi, "Expect ';' after abstract method signature")?;
                Vec::new()
            } else {
                self.consume(TokenType::LBrace, "Expect '{' before method body")?;
                self.block()?
            };
            methods.push(ClassMethod {
                name: mname,
                params,
                param_types,
                return_type,
                body,
                is_static,
                is_abstract: method_abstract,
                visibility,
            });
        }
        self.consume(TokenType::RBrace, "Expect '}' after class body")?;
        Ok(Stmt::ClassStmt {
            name,
            superclass,
            interfaces,
            is_abstract,
            static_fields,
            instance_fields,
            methods,
        })
    }

    fn var_decl(&mut self, is_const: bool) -> Result<Stmt, String> {
        let name = self.consume_ident_or_kw("Expect variable name")?;
        let type_ann = self.parse_optional_type_annotation()?;
        let initializer = if self.match_tok(TokenType::Eq) {
            Some(self.expression()?)
        } else {
            None
        };
        self.consume(TokenType::Semi, "Expect ';' after variable declaration")?;
        Ok(Stmt::LetStmt {
            name,
            initializer,
            is_const,
            type_ann,
        })
    }

    fn function_decl(&mut self) -> Result<Stmt, String> {
        let name = self.consume_ident_or_kw("Expect function name")?;
        self.consume(TokenType::LParen, "Expect '(' after function name")?;
        let mut params = Vec::new();
        let mut param_types = HashMap::new();
        if !self.check(&TokenType::RParen) {
            loop {
                let pname = self.consume_ident_or_kw("Expect parameter name")?;
                if let Some(t) = self.parse_optional_type_annotation()? {
                    param_types.insert(pname.clone(), t);
                }
                params.push(pname);
                if !self.match_tok(TokenType::Comma) {
                    break;
                }
            }
        }
        self.consume(TokenType::RParen, "Expect ')' after parameters")?;
        let return_type = self.parse_optional_type_annotation()?;
        self.consume(TokenType::LBrace, "Expect '{' before function body")?;
        let body = self.block()?;
        Ok(Stmt::FunctionStmt {
            name,
            params,
            param_types,
            return_type,
            body,
        })
    }

    fn statement(&mut self) -> Result<Stmt, String> {
        if self.match_tok(TokenType::If) {
            return self.if_stmt();
        }
        if self.match_tok(TokenType::While) {
            return self.while_stmt();
        }
        if self.match_tok(TokenType::For) {
            return self.for_stmt();
        }
        if self.match_tok(TokenType::Loop) {
            self.consume(TokenType::LBrace, "Expect '{' after loop")?;
            let body = self.block()?;
            return Ok(Stmt::LoopStmt(body));
        }
        if self.match_tok(TokenType::Break) {
            self.consume(TokenType::Semi, "Expect ';' after 'break'")?;
            return Ok(Stmt::BreakStmt);
        }
        if self.match_tok(TokenType::Return) {
            let val = if !self.check(&TokenType::Semi) {
                Some(self.expression()?)
            } else {
                None
            };
            self.consume(TokenType::Semi, "Expect ';' after return statement")?;
            return Ok(Stmt::ReturnStmt(val));
        }
        if self.match_tok(TokenType::Throw) {
            let val = self.expression()?;
            self.consume(TokenType::Semi, "Expect ';' after throw statement")?;
            return Ok(Stmt::ThrowStmt(val));
        }
        if self.match_tok(TokenType::Try) {
            return self.try_catch_stmt();
        }
        if self.match_tok(TokenType::Match) {
            let value = self.expression()?;
            self.consume(TokenType::LBrace, "Expect '{' after match value")?;
            let arms = self.match_arms()?;
            return Ok(Stmt::MatchStmt { value, arms });
        }
        if self.match_tok(TokenType::Say) {
            if self.check(&TokenType::LParen) {
                // Parse as Call(Variable("show"), args)
                self.current -= 1;
                let expr = self.expression()?;
                self.consume(TokenType::Semi, "Expect ';' after statement")?;
                return Ok(Stmt::ExprStmt(expr));
            }
            let expr = self.expression()?;
            self.consume(TokenType::Semi, "Expect ';' after statement")?;
            return Ok(Stmt::PrintStmt(expr));
        }
        if self.match_tok(TokenType::LBrace) {
            return Ok(Stmt::BlockStmt(self.block()?));
        }
        let expr = self.expression()?;
        self.consume(TokenType::Semi, "Expect ';' after expression")?;
        Ok(Stmt::ExprStmt(expr))
    }

    fn block(&mut self) -> Result<Vec<Stmt>, String> {
        let mut stmts = Vec::new();
        while !self.check(&TokenType::RBrace) && !self.is_at_end() {
            stmts.push(Stmt::Line(self.peek().lineno));
            stmts.push(self.declaration()?);
        }
        self.consume(TokenType::RBrace, "Expect '}' after block")?;
        Ok(stmts)
    }

    fn if_stmt(&mut self) -> Result<Stmt, String> {
        self.consume(TokenType::LParen, "Expect '(' after 'when'")?;
        let condition = self.expression()?;
        self.consume(TokenType::RParen, "Expect ')' after condition")?;
        let then_branch = Box::new(self.statement()?);
        let else_branch = if self.match_tok(TokenType::Else) {
            Some(Box::new(self.statement()?))
        } else {
            None
        };
        Ok(Stmt::IfStmt {
            condition,
            then_branch,
            else_branch,
        })
    }

    fn while_stmt(&mut self) -> Result<Stmt, String> {
        self.consume(TokenType::LParen, "Expect '(' after 'while'")?;
        let condition = self.expression()?;
        self.consume(TokenType::RParen, "Expect ')' after condition")?;
        let body = Box::new(self.statement()?);
        Ok(Stmt::WhileStmt { condition, body })
    }

    fn for_stmt(&mut self) -> Result<Stmt, String> {
        let has_paren = self.match_tok(TokenType::LParen);
        let name = self.consume_ident_or_kw("Expect loop variable name")?;
        self.consume(TokenType::Eq, "Expect '=' in for loop")?;
        let start = self.expression()?;
        self.consume(TokenType::To, "Expect 'to' in for loop")?;
        let end = self.expression()?;
        let step = if self.match_tok(TokenType::Step) {
            Some(self.expression()?)
        } else {
            None
        };
        if has_paren {
            self.consume(TokenType::RParen, "Expect ')' after for clause")?;
        }
        self.consume(TokenType::LBrace, "Expect '{' before for body")?;
        let body = self.block()?;
        Ok(Stmt::ForStmt {
            name,
            start,
            end,
            step,
            body,
        })
    }

    fn try_catch_stmt(&mut self) -> Result<Stmt, String> {
        self.consume(TokenType::LBrace, "Expect '{' after try")?;
        let try_block = self.block()?;
        self.consume(TokenType::Catch, "Expect 'catch' after try block")?;
        self.consume(TokenType::LParen, "Expect '(' after catch")?;
        let catch_name = self.consume_ident_or_kw("Expect catch variable name")?;
        self.consume(TokenType::RParen, "Expect ')' after catch variable")?;
        self.consume(TokenType::LBrace, "Expect '{' after catch")?;
        let catch_block = self.block()?;
        Ok(Stmt::TryCatchStmt {
            try_block,
            catch_name,
            catch_block,
        })
    }

    fn match_arms(&mut self) -> Result<Vec<CaseArm>, String> {
        let mut arms = Vec::new();
        while !self.check(&TokenType::RBrace) && !self.is_at_end() {
            self.consume(TokenType::Case, "Expect 'case' in match")?;
            let pattern = self.parse_pattern()?;
            let guard = if self.match_tok(TokenType::If) || self.match_tok(TokenType::Guard) {
                Some(self.expression()?)
            } else {
                None
            };
            self.consume(TokenType::Colon, "Expect ':' after case pattern")?;
            let body = if self.match_tok(TokenType::LBrace) {
                self.block()?
            } else {
                let expr = self.expression()?;
                self.consume(TokenType::Semi, "Expect ';' after case expression")?;
                vec![Stmt::ExprStmt(expr)]
            };
            arms.push(CaseArm {
                pattern,
                guard,
                body,
            });
        }
        self.consume(TokenType::RBrace, "Expect '}' after match")?;
        Ok(arms)
    }

    fn parse_pattern(&mut self) -> Result<Pattern, String> {
        let first = self.parse_single_pattern()?;
        if self.check(&TokenType::Pipe) {
            let mut pats = vec![first];
            while self.match_tok(TokenType::Pipe) {
                pats.push(self.parse_single_pattern()?);
            }
            Ok(Pattern::Or(pats))
        } else {
            Ok(first)
        }
    }

    fn parse_single_pattern(&mut self) -> Result<Pattern, String> {
        if self.match_tok(TokenType::Minus) {
            let tok = self.consume(TokenType::Number, "Expect number after '-' in pattern")?.clone();
            let neg = match tok.literal {
                LiteralVal::Int(i) => LiteralVal::Int(-i),
                LiteralVal::Float(f) => LiteralVal::Float(-f),
                _ => LiteralVal::None,
            };
            return Ok(Pattern::Literal(neg, None));
        }
        if self.match_tok(TokenType::Number) {
            return Ok(Pattern::Literal(self.previous().literal.clone(), None));
        }
        if self.match_tok(TokenType::String) {
            return Ok(Pattern::Literal(self.previous().literal.clone(), None));
        }
        if self.match_tok(TokenType::True) {
            return Ok(Pattern::Literal(LiteralVal::None, Some(true)));
        }
        if self.match_tok(TokenType::False) {
            return Ok(Pattern::Literal(LiteralVal::None, Some(false)));
        }
        if self.match_tok(TokenType::Null) {
            return Ok(Pattern::Literal(LiteralVal::None, None));
        }
        if self.match_tok(TokenType::LBracket) {
            let mut elems = Vec::new();
            if !self.check(&TokenType::RBracket) {
                loop {
                    elems.push(self.parse_pattern()?);
                    if !self.match_tok(TokenType::Comma) {
                        break;
                    }
                    if self.check(&TokenType::RBracket) {
                        break;
                    }
                }
            }
            self.consume(TokenType::RBracket, "Expect ']' after list pattern")?;
            return Ok(Pattern::List(elems));
        }
        if self.match_tok(TokenType::LParen) {
            let mut elems = Vec::new();
            if !self.check(&TokenType::RParen) {
                loop {
                    elems.push(self.parse_pattern()?);
                    if !self.match_tok(TokenType::Comma) {
                        break;
                    }
                    if self.check(&TokenType::RParen) {
                        break;
                    }
                }
            }
            self.consume(TokenType::RParen, "Expect ')' after tuple pattern")?;
            return Ok(Pattern::Tuple(elems));
        }
        if self.match_tok(TokenType::LBrace) {
            let mut entries = Vec::new();
            if !self.check(&TokenType::RBrace) {
                loop {
                    let key = if self.match_tok(TokenType::String) {
                        match &self.previous().literal {
                            LiteralVal::Str(s) => s.clone(),
                            _ => String::new(),
                        }
                    } else {
                        self.consume_ident_or_kw("Expect key in dict pattern")?
                    };
                    self.consume(TokenType::Colon, "Expect ':' after key in dict pattern")?;
                    let pat = self.parse_pattern()?;
                    entries.push((key, pat));
                    if !self.match_tok(TokenType::Comma) {
                        break;
                    }
                    if self.check(&TokenType::RBrace) {
                        break;
                    }
                }
            }
            self.consume(TokenType::RBrace, "Expect '}' after dict pattern")?;
            return Ok(Pattern::Dict(entries));
        }
        if self.match_tok(TokenType::Ident)
            || self.match_tok(TokenType::Set)
            || self.match_tok(TokenType::TypeKeyword)
        {
            let name = self.previous().lexeme.clone();
            if name == "_" {
                return Ok(Pattern::Wildcard);
            }
            if matches!(
                name.as_str(),
                "int" | "str" | "string" | "float" | "bool" | "boolean" | "list" | "tuple" | "dict" | "set"
            ) {
                return Ok(Pattern::Type(name));
            }
            return Ok(Pattern::Variable(name));
        }
        Err(format!("Invalid pattern at line {}", self.peek().lineno))
    }

    fn expression(&mut self) -> Result<Expr, String> {
        self.assignment()
    }

    fn assignment(&mut self) -> Result<Expr, String> {
        let expr = self.or_expr()?;
        if self.match_tok(TokenType::Eq) {
            let eq_line = self.previous().lineno;
            if !matches!(expr, Expr::Variable(_) | Expr::Member { .. } | Expr::Subscript { .. }) {
                return Err(format!("[line {}] Invalid assignment target.", eq_line));
            }
            let value = self.assignment()?;
            return Ok(Expr::Assign {
                target: Box::new(expr),
                value: Box::new(value),
            });
        }
        Ok(expr)
    }

    fn or_expr(&mut self) -> Result<Expr, String> {
        let mut expr = self.and_expr()?;
        while self.match_tok(TokenType::OrOr) {
            let right = self.and_expr()?;
            expr = Expr::Binary {
                left: Box::new(expr),
                op: "||".to_string(),
                right: Box::new(right),
            };
        }
        Ok(expr)
    }

    fn and_expr(&mut self) -> Result<Expr, String> {
        let mut expr = self.equality()?;
        while self.match_tok(TokenType::AndAnd) {
            let right = self.equality()?;
            expr = Expr::Binary {
                left: Box::new(expr),
                op: "&&".to_string(),
                right: Box::new(right),
            };
        }
        Ok(expr)
    }

    fn equality(&mut self) -> Result<Expr, String> {
        let mut expr = self.comparison()?;
        loop {
            if self.match_tok(TokenType::EqEq) || self.match_tok(TokenType::BangEq) {
                let op = self.previous().lexeme.clone();
                let right = self.comparison()?;
                expr = Expr::Binary {
                    left: Box::new(expr),
                    op,
                    right: Box::new(right),
                };
            } else if self.match_tok(TokenType::Is) {
                let pattern = self.parse_pattern()?;
                expr = Expr::IsPattern {
                    expr: Box::new(expr),
                    pattern,
                };
            } else {
                break;
            }
        }
        Ok(expr)
    }

    fn comparison(&mut self) -> Result<Expr, String> {
        let mut expr = self.term()?;
        while self.match_tok(TokenType::Lt)
            || self.match_tok(TokenType::Lte)
            || self.match_tok(TokenType::Gt)
            || self.match_tok(TokenType::Gte)
        {
            let op = self.previous().lexeme.clone();
            let right = self.term()?;
            expr = Expr::Binary {
                left: Box::new(expr),
                op,
                right: Box::new(right),
            };
        }
        Ok(expr)
    }

    fn term(&mut self) -> Result<Expr, String> {
        let mut expr = self.factor()?;
        while self.match_tok(TokenType::Plus) || self.match_tok(TokenType::Minus) {
            let op = self.previous().lexeme.clone();
            let right = self.factor()?;
            expr = Expr::Binary {
                left: Box::new(expr),
                op,
                right: Box::new(right),
            };
        }
        Ok(expr)
    }

    fn factor(&mut self) -> Result<Expr, String> {
        let mut expr = self.unary()?;
        while self.match_tok(TokenType::Star)
            || self.match_tok(TokenType::Slash)
            || self.match_tok(TokenType::Perc)
        {
            let op = self.previous().lexeme.clone();
            let right = self.unary()?;
            expr = Expr::Binary {
                left: Box::new(expr),
                op,
                right: Box::new(right),
            };
        }
        Ok(expr)
    }

    fn unary(&mut self) -> Result<Expr, String> {
        if self.match_tok(TokenType::Bang) || self.match_tok(TokenType::Minus) {
            let op = self.previous().lexeme.clone();
            let operand = self.unary()?;
            return Ok(Expr::Unary {
                op,
                operand: Box::new(operand),
            });
        }
        self.call()
    }

    fn call(&mut self) -> Result<Expr, String> {
        let mut expr = self.primary()?;
        loop {
            if self.match_tok(TokenType::LParen) {
                let mut args = Vec::new();
                if !self.check(&TokenType::RParen) {
                    loop {
                        args.push(self.expression()?);
                        if !self.match_tok(TokenType::Comma) {
                            break;
                        }
                    }
                }
                self.consume(TokenType::RParen, "Expect ')' after arguments")?;
                expr = Expr::Call {
                    callee: Box::new(expr),
                    arguments: args,
                };
            } else if self.match_tok(TokenType::LBracket) {
                let index = self.expression()?;
                self.consume(TokenType::RBracket, "Expect ']' after subscript")?;
                expr = Expr::Subscript {
                    base: Box::new(expr),
                    index: Box::new(index),
                };
            } else if self.match_tok(TokenType::Dot) {
                let name = self.consume_ident_or_kw("Expect property name after '.'")?;
                expr = Expr::Member {
                    base: Box::new(expr),
                    name,
                };
            } else {
                break;
            }
        }
        Ok(expr)
    }

    fn primary(&mut self) -> Result<Expr, String> {
        if self.match_tok(TokenType::False) {
            return Ok(Expr::Literal(LiteralVal::None, Some(false)));
        }
        if self.match_tok(TokenType::True) {
            return Ok(Expr::Literal(LiteralVal::None, Some(true)));
        }
        if self.match_tok(TokenType::Null) {
            return Ok(Expr::Literal(LiteralVal::None, None));
        }
        if self.match_tok(TokenType::Number) || self.match_tok(TokenType::String) {
            return Ok(Expr::Literal(self.previous().literal.clone(), None));
        }
        if self.match_tok(TokenType::Say) {
            return Ok(Expr::Variable("show".to_string()));
        }
        if self.match_tok(TokenType::This) {
            return Ok(Expr::Variable("this".to_string()));
        }
        if self.match_tok(TokenType::Super) {
            self.consume(TokenType::Dot, "Expect '.' after 'super'")?;
            let method = self.consume_ident_or_kw("Expect superclass method name")?;
            return Ok(Expr::SuperMember { method });
        }
        if self.match_tok(TokenType::New) {
            let cname = self.consume_ident_or_kw("Expect class name after 'new'")?;
            self.consume(TokenType::LParen, "Expect '(' after class name")?;
            let mut args = Vec::new();
            if !self.check(&TokenType::RParen) {
                loop {
                    args.push(self.expression()?);
                    if !self.match_tok(TokenType::Comma) {
                        break;
                    }
                }
            }
            self.consume(TokenType::RParen, "Expect ')' after constructor arguments")?;
            return Ok(Expr::Call {
                callee: Box::new(Expr::Variable(cname)),
                arguments: args,
            });
        }
        if self.match_tok(TokenType::Ident) {
            return Ok(Expr::Variable(self.previous().lexeme.clone()));
        }
        if self.match_tok(TokenType::Function) {
            self.consume(TokenType::LParen, "Expect '(' after fn")?;
            let mut params = Vec::new();
            let mut param_types = HashMap::new();
            if !self.check(&TokenType::RParen) {
                loop {
                    let pname = self.consume_ident_or_kw("Expect parameter name")?;
                    if let Some(t) = self.parse_optional_type_annotation()? {
                        param_types.insert(pname.clone(), t);
                    }
                    params.push(pname);
                    if !self.match_tok(TokenType::Comma) {
                        break;
                    }
                }
            }
            self.consume(TokenType::RParen, "Expect ')' after parameters")?;
            let return_type = self.parse_optional_type_annotation()?;
            self.consume(TokenType::LBrace, "Expect '{' before fn body")?;
            let body = self.block()?;
            return Ok(Expr::FunctionExpr {
                params,
                param_types,
                return_type,
                body,
            });
        }
        if self.match_tok(TokenType::Match) {
            let value = self.expression()?;
            self.consume(TokenType::LBrace, "Expect '{' after match value")?;
            let arms = self.match_arms()?;
            return Ok(Expr::MatchExpr {
                value: Box::new(value),
                arms,
            });
        }
        if self.match_tok(TokenType::LBracket) {
            let mut elems = Vec::new();
            if !self.check(&TokenType::RBracket) {
                loop {
                    elems.push(self.expression()?);
                    if !self.match_tok(TokenType::Comma) || self.check(&TokenType::RBracket) {
                        break;
                    }
                }
            }
            self.consume(TokenType::RBracket, "Expect ']' after list")?;
            return Ok(Expr::ListLiteral(elems));
        }
        if self.match_tok(TokenType::LParen) {
            if self.match_tok(TokenType::RParen) {
                return Ok(Expr::TupleLiteral(Vec::new()));
            }
            let first = self.expression()?;
            if self.match_tok(TokenType::Comma) {
                let mut elems = vec![first];
                if !self.check(&TokenType::RParen) {
                    loop {
                        elems.push(self.expression()?);
                        if !self.match_tok(TokenType::Comma) || self.check(&TokenType::RParen) {
                            break;
                        }
                    }
                }
                self.consume(TokenType::RParen, "Expect ')' after tuple")?;
                return Ok(Expr::TupleLiteral(elems));
            }
            self.consume(TokenType::RParen, "Expect ')' after grouping")?;
            return Ok(Expr::Grouping(Box::new(first)));
        }
        if self.match_tok(TokenType::Set) {
            self.consume(TokenType::LBrace, "Expect '{' after set")?;
            let mut elems = Vec::new();
            if !self.check(&TokenType::RBrace) {
                loop {
                    elems.push(self.expression()?);
                    if !self.match_tok(TokenType::Comma) || self.check(&TokenType::RBrace) {
                        break;
                    }
                }
            }
            self.consume(TokenType::RBrace, "Expect '}' after set")?;
            return Ok(Expr::SetLiteral(elems));
        }
        if self.match_tok(TokenType::Array) {
            self.consume(TokenType::LBracket, "Expect '[' after array")?;
            let size_expr = self.expression()?;
            self.consume(TokenType::RBracket, "Expect ']' after array size")?;
            return Ok(Expr::ArrayLiteral(Box::new(size_expr)));
        }
        if self.match_tok(TokenType::LBrace) {
            if self.match_tok(TokenType::RBrace) {
                return Ok(Expr::DictLiteral(Vec::new()));
            }
            let mut is_dict = false;
            let first_key = if self.check(&TokenType::Ident) {
                let ident_tok = self.advance().lexeme.clone();
                if self.match_tok(TokenType::Colon) {
                    is_dict = true;
                    Expr::Literal(LiteralVal::Str(ident_tok), None)
                } else {
                    self.current -= 1;
                    self.expression()?
                }
            } else {
                let e = self.expression()?;
                if self.match_tok(TokenType::Colon) {
                    is_dict = true;
                }
                e
            };

            if is_dict {
                let first_val = self.expression()?;
                let mut entries = vec![(first_key, first_val)];
                while self.match_tok(TokenType::Comma) {
                    if self.check(&TokenType::RBrace) {
                        break;
                    }
                    let key = if self.check(&TokenType::Ident) {
                        let ident_tok = self.advance().lexeme.clone();
                        if self.check(&TokenType::Colon) {
                            Expr::Literal(LiteralVal::Str(ident_tok), None)
                        } else {
                            self.current -= 1;
                            self.expression()?
                        }
                    } else {
                        self.expression()?
                    };
                    self.consume(TokenType::Colon, "Expect ':' in dict literal")?;
                    let val = self.expression()?;
                    entries.push((key, val));
                }
                self.consume(TokenType::RBrace, "Expect '}' after dict literal")?;
                return Ok(Expr::DictLiteral(entries));
            } else {
                let mut elems = vec![first_key];
                while self.match_tok(TokenType::Comma) {
                    if self.check(&TokenType::RBrace) {
                        break;
                    }
                    elems.push(self.expression()?);
                }
                self.consume(TokenType::RBrace, "Expect '}' after set literal")?;
                return Ok(Expr::SetLiteral(elems));
            }
        }

        Err(format!(
            "Expect expression, got {:?} at line {}",
            self.peek().ty,
            self.peek().lineno
        ))
    }
}
