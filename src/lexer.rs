#[derive(Debug, Clone, PartialEq)]
pub enum TokenType {
    Eof,
    Colon,
    LBracket,
    RBracket,
    Set,
    Array,
    LBrace,
    RBrace,
    LParen,
    RParen,
    Semi,
    Comma,
    Dot,
    Plus,
    Minus,
    Star,
    Slash,
    Perc,
    Bang,
    Eq,
    Lt,
    Gt,
    EqEq,
    BangEq,
    Lte,
    Gte,
    AndAnd,
    OrOr,
    Pipe,
    Decl,
    MethodColon,
    Ident,
    Number,
    String,
    Const,
    Var,
    If,
    Else,
    While,
    For,
    Loop,
    To,
    Step,
    True,
    False,
    Null,
    Function,
    Return,
    Say,
    Break,
    Try,
    Catch,
    Throw,
    Match,
    Case,
    Guard,
    Is,
    Class,
    Extends,
    Implements,
    Interface,
    Abstract,
    Static,
    TypeKeyword,
    Public,
    Private,
    Protected,
    New,
    This,
    Super,
    Import,
}

#[derive(Debug, Clone)]
pub enum LiteralVal {
    None,
    Int(i64),
    Float(f64),
    Str(String),
}

#[derive(Debug, Clone)]
pub struct Token {
    pub ty: TokenType,
    pub lexeme: String,
    pub literal: LiteralVal,
    pub lineno: usize,
    pub col: usize,
}

pub struct Lexer {
    chars: Vec<char>,
    start: usize,
    current: usize,
    lineno: usize,
    col: usize,
    tokens: Vec<Token>,
}

impl Lexer {
    pub fn new(source: &str) -> Self {
        Self {
            chars: source.chars().collect(),
            start: 0,
            current: 0,
            lineno: 1,
            col: 1,
            tokens: Vec::new(),
        }
    }

    pub fn lex(mut self) -> Result<Vec<Token>, String> {
        while !self.is_at_end() {
            self.start = self.current;
            self.scan_token()?;
        }
        self.tokens.push(Token {
            ty: TokenType::Eof,
            lexeme: String::new(),
            literal: LiteralVal::None,
            lineno: self.lineno,
            col: self.col,
        });
        Ok(self.tokens)
    }

    fn is_at_end(&self) -> bool {
        self.current >= self.chars.len()
    }

    fn advance(&mut self) -> char {
        let ch = self.chars[self.current];
        self.current += 1;
        if ch == '\n' {
            self.lineno += 1;
            self.col = 1;
        } else {
            self.col += 1;
        }
        ch
    }

    fn peek(&self) -> char {
        if self.is_at_end() {
            '\0'
        } else {
            self.chars[self.current]
        }
    }

    fn peek_next(&self) -> char {
        if self.current + 1 >= self.chars.len() {
            '\0'
        } else {
            self.chars[self.current + 1]
        }
    }

    fn match_char(&mut self, expected: char) -> bool {
        if self.is_at_end() || self.chars[self.current] != expected {
            return false;
        }
        self.advance();
        true
    }

    fn add_token(&mut self, ty: TokenType, literal: LiteralVal) {
        let lexeme: String = self.chars[self.start..self.current].iter().collect();
        let start_col = self.col.saturating_sub(self.current - self.start).max(1);
        self.tokens.push(Token {
            ty,
            lexeme,
            literal,
            lineno: self.lineno,
            col: start_col,
        });
    }

    fn scan_token(&mut self) -> Result<(), String> {
        let c = self.advance();
        if matches!(c, ' ' | '\r' | '\n' | '\t') {
            return Ok(());
        }
        if c == '/' {
            if self.match_char('/') {
                while self.peek() != '\n' && !self.is_at_end() {
                    self.advance();
                }
                return Ok(());
            }
            if self.match_char('*') {
                while !self.is_at_end() {
                    if self.peek() == '*' && self.peek_next() == '/' {
                        self.advance();
                        self.advance();
                        return Ok(());
                    }
                    self.advance();
                }
                return Err(format!("Unterminated block comment at line {}", self.lineno));
            }
            self.add_token(TokenType::Slash, LiteralVal::None);
            return Ok(());
        }

        match c {
            '[' => self.add_token(TokenType::LBracket, LiteralVal::None),
            ']' => self.add_token(TokenType::RBracket, LiteralVal::None),
            '{' => self.add_token(TokenType::LBrace, LiteralVal::None),
            '}' => self.add_token(TokenType::RBrace, LiteralVal::None),
            '(' => self.add_token(TokenType::LParen, LiteralVal::None),
            ')' => self.add_token(TokenType::RParen, LiteralVal::None),
            ';' => self.add_token(TokenType::Semi, LiteralVal::None),
            ',' => self.add_token(TokenType::Comma, LiteralVal::None),
            '.' => self.add_token(TokenType::Dot, LiteralVal::None),
            '+' => self.add_token(TokenType::Plus, LiteralVal::None),
            '-' => self.add_token(TokenType::Minus, LiteralVal::None),
            '*' => self.add_token(TokenType::Star, LiteralVal::None),
            '%' => self.add_token(TokenType::Perc, LiteralVal::None),
            ':' => {
                if self.match_char('=') {
                    self.add_token(TokenType::Decl, LiteralVal::None);
                } else if self.match_char(':') {
                    self.add_token(TokenType::MethodColon, LiteralVal::None);
                } else {
                    self.add_token(TokenType::Colon, LiteralVal::None);
                }
            }
            '!' => {
                if self.match_char('=') {
                    self.add_token(TokenType::BangEq, LiteralVal::None);
                } else {
                    self.add_token(TokenType::Bang, LiteralVal::None);
                }
            }
            '=' => {
                if self.match_char('=') {
                    self.add_token(TokenType::EqEq, LiteralVal::None);
                } else {
                    self.add_token(TokenType::Eq, LiteralVal::None);
                }
            }
            '<' => {
                if self.match_char('=') {
                    self.add_token(TokenType::Lte, LiteralVal::None);
                } else {
                    self.add_token(TokenType::Lt, LiteralVal::None);
                }
            }
            '>' => {
                if self.match_char('=') {
                    self.add_token(TokenType::Gte, LiteralVal::None);
                } else {
                    self.add_token(TokenType::Gt, LiteralVal::None);
                }
            }
            '&' => {
                if self.match_char('&') {
                    self.add_token(TokenType::AndAnd, LiteralVal::None);
                } else {
                    return Err(format!("Unexpected '&' at line {}", self.lineno));
                }
            }
            '|' => {
                if self.match_char('|') {
                    self.add_token(TokenType::OrOr, LiteralVal::None);
                } else {
                    self.add_token(TokenType::Pipe, LiteralVal::None);
                }
            }
            '"' | '\'' => self.string(c)?,
            _ if c.is_ascii_digit() => self.number()?,
            _ if c.is_ascii_alphabetic() || c == '_' => self.identifier(),
            _ => return Err(format!("Unexpected character '{}' at line {}", c, self.lineno)),
        }
        Ok(())
    }

    fn string(&mut self, quote: char) -> Result<(), String> {
        let mut s = String::new();
        while !self.is_at_end() && self.peek() != quote {
            let ch = self.advance();
            if ch == '\\' && !self.is_at_end() {
                let esc = self.advance();
                match esc {
                    'n' => s.push('\n'),
                    't' => s.push('\t'),
                    'r' => s.push('\r'),
                    '\\' => s.push('\\'),
                    '"' => s.push('"'),
                    '\'' => s.push('\''),
                    other => {
                        s.push('\\');
                        s.push(other);
                    }
                }
            } else {
                s.push(ch);
            }
        }
        if self.is_at_end() {
            return Err(format!("Unterminated string at line {}", self.lineno));
        }
        self.advance();
        self.add_token(TokenType::String, LiteralVal::Str(s));
        Ok(())
    }

    fn number(&mut self) -> Result<(), String> {
        while self.peek().is_ascii_digit() {
            self.advance();
        }
        let mut is_float = false;
        if self.peek() == '.' && self.peek_next().is_ascii_digit() {
            is_float = true;
            self.advance();
            while self.peek().is_ascii_digit() {
                self.advance();
            }
        }
        let text: String = self.chars[self.start..self.current].iter().collect();
        if is_float {
            let v: f64 = text.parse().map_err(|_| format!("Invalid float '{}'", text))?;
            self.add_token(TokenType::Number, LiteralVal::Float(v));
        } else {
            let v: i64 = text.parse().map_err(|_| format!("Invalid int '{}'", text))?;
            self.add_token(TokenType::Number, LiteralVal::Int(v));
        }
        Ok(())
    }

    fn identifier(&mut self) {
        while self.peek().is_ascii_alphanumeric() || self.peek() == '_' {
            self.advance();
        }
        let text: String = self.chars[self.start..self.current].iter().collect();
        let ty = match text.as_str() {
            "const" => TokenType::Const,
            "var" => TokenType::Var,
            "when" => TokenType::If,
            "else" => TokenType::Else,
            "while" => TokenType::While,
            "for" => TokenType::For,
            "loop" => TokenType::Loop,
            "to" => TokenType::To,
            "step" => TokenType::Step,
            "true" => TokenType::True,
            "false" => TokenType::False,
            "null" => TokenType::Null,
            "fn" | "function" => TokenType::Function,
            "give" => TokenType::Return,
            "show" => TokenType::Say,
            "break" => TokenType::Break,
            "try" => TokenType::Try,
            "catch" => TokenType::Catch,
            "throw" => TokenType::Throw,
            "set" => TokenType::Set,
            "array" => TokenType::Array,
            "match" => TokenType::Match,
            "case" => TokenType::Case,
            "guard" => TokenType::Guard,
            "is" => TokenType::Is,
            "class" => TokenType::Class,
            "extends" => TokenType::Extends,
            "implements" => TokenType::Implements,
            "interface" => TokenType::Interface,
            "abstract" => TokenType::Abstract,
            "static" => TokenType::Static,
            "public" => TokenType::Public,
            "private" => TokenType::Private,
            "protected" => TokenType::Protected,
            "new" => TokenType::New,
            "this" => TokenType::This,
            "super" => TokenType::Super,
            "import" => TokenType::Import,
            "int" | "float" | "number" | "string" | "bool" | "list" | "tuple" | "dict" | "any" => {
                TokenType::TypeKeyword
            }
            _ => TokenType::Ident,
        };
        self.add_token(ty, LiteralVal::None);
    }
}
