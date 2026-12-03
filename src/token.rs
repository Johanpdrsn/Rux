#[derive(Clone, Debug)]
pub struct TokenResult<'a> {
    pub line: u32,
    pub token_type: TokenType,
    pub data: Result<Token<'a>, String>,
}

impl<'a> TokenResult<'a> {
    pub fn invalid() -> Self {
        TokenResult {
            line: 0,
            token_type: TokenType::Error,
            data: Err(String::from("Invalid")),
        }
    }

    pub fn lexeme(&self) -> &'a str {
        match &self.data {
            Ok(tok) => tok.lexeme,
            Err(_) => "",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Token<'a> {
    pub lexeme: &'a str,
}

#[derive(PartialEq, Eq, Debug, Clone, Copy)]
pub enum TokenType {
    // Single-character tokens.
    LeftParen,
    RightParen,
    LeftBrace,
    RightBrace,
    Comma,
    Dot,
    Minus,
    Plus,
    Semicolon,
    Slash,
    Star,

    // One or two character tokens.
    Bang,
    BangEqual,
    Equal,
    EqualEqual,
    Greater,
    GreaterEqual,
    Less,
    LessEqual,

    // Literals.
    Identifier,
    String,
    Number,

    // Keywords.
    And,
    Class,
    Else,
    False,
    For,
    Fun,
    If,
    Nil,
    Or,
    Print,
    Return,
    Super,
    This,
    True,
    Var,
    While,

    Error,
    Eof,
}
