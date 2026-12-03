use crate::token::{Token, TokenResult, TokenType};
use std::{iter::Peekable, str::Chars};

#[derive(Debug)]
pub struct Scanner<'a> {
    source: &'a str,
    start: usize,
    current: usize,
    line: u32,
    chars: Peekable<Chars<'a>>,
}

impl<'a> Scanner<'a> {
    pub fn new(source: &'a str) -> Self {
        Scanner {
            source,
            start: 0,
            current: 0,
            line: 1,
            chars: source.chars().peekable(),
        }
    }

    pub fn scan_token(&mut self) -> TokenResult<'a> {
        self.skip_whitespace();
        self.start = self.current;
        match self.advance() {
            Some(c) => match c {
                _ if Scanner::is_alpha(c) => self.identifier(),
                _ if Scanner::is_digit(c) => self.number(),

                // Single-char tokens
                '(' => self.make_token(TokenType::LeftParen),
                ')' => self.make_token(TokenType::RightParen),
                '{' => self.make_token(TokenType::LeftBrace),
                '}' => self.make_token(TokenType::RightBrace),
                ';' => self.make_token(TokenType::Semicolon),
                ',' => self.make_token(TokenType::Comma),
                '.' => self.make_token(TokenType::Dot),
                '-' => self.make_token(TokenType::Minus),
                '+' => self.make_token(TokenType::Plus),
                '/' => self.make_token(TokenType::Slash),
                '*' => self.make_token(TokenType::Star),

                // Two-char tokens
                '!' => self.make_token_if_matches('=', TokenType::BangEqual, TokenType::Bang),
                '=' => self.make_token_if_matches('=', TokenType::EqualEqual, TokenType::Equal),
                '<' => self.make_token_if_matches('=', TokenType::LessEqual, TokenType::Less),
                '>' => self.make_token_if_matches('=', TokenType::GreaterEqual, TokenType::Greater),

                '"' => self.string(),

                _ => self.make_error_token("Unexpected character."),
            },
            None => self.make_eof_token(),
        }
    }

    fn skip_whitespace(&mut self) {
        loop {
            match self.peek() {
                Some(' ') | Some('\t') | Some('\r') => {
                    self.advance();
                }
                Some('\n') => {
                    self.line += 1;
                    self.advance();
                }
                Some('/') => {
                    if self.peek_next() == Some('/') {
                        while !self.peek_matches('\n') && !self.is_eof() {
                            self.advance();
                        }
                    } else {
                        break;
                    }
                }
                _ => break,
            }
        }
    }

    fn make_token(&self, token_type: TokenType) -> TokenResult<'a> {
        TokenResult {
            line: self.line,
            token_type,
            data: Ok(Token {
                lexeme: &self.source[self.start..self.current],
            }),
        }
    }

    fn make_identifier_token(&self) -> TokenResult<'a> {
        let lexeme = &self.source[self.start..self.current];
        let token_type = match lexeme {
            "and" => TokenType::And,
            "class" => TokenType::Class,
            "else" => TokenType::Else,
            "false" => TokenType::False,
            "for" => TokenType::For,
            "fun" => TokenType::Fun,
            "if" => TokenType::If,
            "nil" => TokenType::Nil,
            "or" => TokenType::Or,
            "print" => TokenType::Print,
            "return" => TokenType::Return,
            "super" => TokenType::Super,
            "this" => TokenType::This,
            "true" => TokenType::True,
            "var" => TokenType::Var,
            "while" => TokenType::While,
            _ => TokenType::Identifier,
        };
        self.make_token(token_type)
    }

    fn identifier(&mut self) -> TokenResult<'a> {
        while self.peek_is_alpha() || self.peek_is_digit() {
            self.advance();
        }
        self.make_identifier_token()
    }

    fn number(&mut self) -> TokenResult<'a> {
        while self.peek_is_digit() {
            self.advance();
        }
        // Look for a fractional part only when '.' is followed by a digit.
        if self.peek_matches('.') && self.peek_next().is_some_and(Scanner::is_digit) {
            self.advance();
            while self.peek_is_digit() {
                self.advance();
            }
        }
        self.make_token(TokenType::Number)
    }

    fn string(&mut self) -> TokenResult<'a> {
        // The opening '"' is already consumed.
        self.start += 1;

        while !self.peek_matches('"') && !self.is_eof() {
            if self.peek_matches('\n') {
                self.line += 1;
            }
            self.advance();
        }

        if self.is_eof() {
            self.make_error_token("Unterminated string.")
        } else {
            let return_token = self.make_token(TokenType::String);
            self.advance();
            return_token
        }
    }

    fn make_error_token(&self, message: &str) -> TokenResult<'a> {
        TokenResult {
            line: self.line,
            token_type: TokenType::Error,
            data: Err(message.to_string()),
        }
    }

    fn make_eof_token(&self) -> TokenResult<'a> {
        TokenResult {
            line: self.line,
            token_type: TokenType::Eof,
            data: Ok(Token { lexeme: "" }),
        }
    }

    fn make_token_if_matches(
        &mut self,
        expected: char,
        on_match: TokenType,
        otherwise: TokenType,
    ) -> TokenResult<'a> {
        if self.matches(expected) {
            self.make_token(on_match)
        } else {
            self.make_token(otherwise)
        }
    }

    fn matches(&mut self, expected: char) -> bool {
        match self.peek() {
            Some(&c) if c == expected => {
                self.advance();
                true
            }
            _ => false,
        }
    }

    fn advance(&mut self) -> Option<char> {
        let c = self.chars.next()?;
        self.current += c.len_utf8();
        Some(c)
    }

    fn peek(&mut self) -> Option<&char> {
        self.chars.peek()
    }

    fn peek_next(&self) -> Option<char> {
        let mut iter = self.chars.clone();
        iter.next()?;
        iter.next()
    }

    fn is_eof(&mut self) -> bool {
        self.peek().is_none()
    }

    fn peek_matches(&mut self, expected: char) -> bool {
        self.peek() == Some(&expected)
    }

    fn peek_is_alpha(&mut self) -> bool {
        self.peek().is_some_and(|&c| Scanner::is_alpha(c))
    }

    fn peek_is_digit(&mut self) -> bool {
        self.peek().is_some_and(|&c| Scanner::is_digit(c))
    }

    fn is_alpha(c: char) -> bool {
        c.is_ascii_alphabetic() || c == '_'
    }

    fn is_digit(c: char) -> bool {
        c.is_ascii_digit()
    }
}

#[cfg(test)]
mod tests {
    use crate::{scanner, token::TokenType};

    #[test]
    fn peek() {
        let source = String::from("1234");
        let mut scanner = scanner::Scanner::new(&source);
        assert!(scanner.peek_matches('1'));

        assert_eq!(scanner.advance(), Some('1'));
        assert!(scanner.peek_matches('2'));

        assert_eq!(scanner.advance(), Some('2'));
        assert!(scanner.peek_matches('3'));
    }

    #[test]
    fn empty_source() {
        assert_token("", TokenType::Eof);
        assert_token("    ", TokenType::Eof);
        assert_token("\r\t\t \t", TokenType::Eof);
        assert_token("\n", TokenType::Eof);
    }

    #[test]
    fn error_source() {
        assert_error_token("%");
        assert_error_token("@");
        assert_error_token("\"unterminated");
    }

    #[test]
    fn single_chars() {
        assert_token("", TokenType::Eof);
        assert_token("(", TokenType::LeftParen);
        assert_token("}", TokenType::RightBrace);
        assert_token("-", TokenType::Minus);
        assert_token("+", TokenType::Plus);
        assert_token("/", TokenType::Slash);
    }

    #[test]
    fn double_chars() {
        assert_token("==", TokenType::EqualEqual);
        assert_token("!=", TokenType::BangEqual);
        assert_token(">", TokenType::Greater);
        assert_token(">=", TokenType::GreaterEqual);
        assert_token("<", TokenType::Less);
        assert_token("<=", TokenType::LessEqual);
    }

    #[test]
    fn full_source() {
        assert_tokens("+-", &[TokenType::Plus, TokenType::Minus]);
        assert_tokens("===", &[TokenType::EqualEqual, TokenType::Equal]);
        assert_tokens(
            "()\n{}",
            &[
                TokenType::LeftParen,
                TokenType::RightParen,
                TokenType::LeftBrace,
                TokenType::RightBrace,
            ],
        );
    }

    #[test]
    fn comments() {
        assert_tokens("//pepe", &[]);
        assert_tokens("+\n//pepe", &[TokenType::Plus]);
        assert_tokens("/\n", &[TokenType::Slash]);
        assert_tokens("/\n//pepe", &[TokenType::Slash]);
        assert_tokens("/\n//pepe\n/", &[TokenType::Slash, TokenType::Slash]);
    }

    #[test]
    fn strings() {
        assert_token_lexeme("\"pepe\"", TokenType::String, "pepe");
        assert_token_lexeme("\"pepe\"\n", TokenType::String, "pepe");
        assert_token_lexeme("\"pepe\"\n\n", TokenType::String, "pepe");
        assert_token_lexeme("\"\"", TokenType::String, "");
        assert_token_lexeme("\"héllo 🌍\"", TokenType::String, "héllo 🌍");
    }

    #[test]
    fn numbers() {
        assert_token_lexeme("0", TokenType::Number, "0");
        assert_token_lexeme("4", TokenType::Number, "4");
        assert_token_lexeme("42", TokenType::Number, "42");
        assert_token_lexeme("13.99", TokenType::Number, "13.99");
        assert_tokens(
            "123.foo",
            &[TokenType::Number, TokenType::Dot, TokenType::Identifier],
        );
    }

    #[test]
    fn identifier() {
        assert_token("class", TokenType::Class);
        assert_token("if", TokenType::If);
        assert_token("while", TokenType::While);
        assert_token("true", TokenType::True);
        assert_token("false", TokenType::False);

        assert_token_lexeme("pepe", TokenType::Identifier, "pepe");
        assert_token_lexeme("for1", TokenType::Identifier, "for1");
        assert_token_lexeme("whiles", TokenType::Identifier, "whiles");
        assert_token_lexeme("_under_score", TokenType::Identifier, "_under_score");
    }

    fn assert_token(source: &str, expected_type: TokenType) {
        let mut scanner = scanner::Scanner::new(source);
        let token = scanner.scan_token();
        assert_eq!(token.token_type, expected_type);
        assert_eq!(scanner.scan_token().token_type, TokenType::Eof);
    }

    fn assert_token_lexeme(source: &str, expected_type: TokenType, expected_lexeme: &str) {
        let mut scanner = scanner::Scanner::new(source);
        let token = scanner.scan_token();
        let data = token.data.unwrap();

        assert_eq!(token.token_type, expected_type);
        assert_eq!(data.lexeme, expected_lexeme);
        assert_eq!(scanner.scan_token().token_type, TokenType::Eof);
    }

    fn assert_tokens(source: &str, expected_tokens: &[TokenType]) {
        let mut scanner = scanner::Scanner::new(source);
        for expected in expected_tokens {
            let actual = scanner.scan_token();
            assert_eq!(actual.token_type, *expected);
        }
        assert_eq!(scanner.scan_token().token_type, TokenType::Eof);
    }

    fn assert_error_token(source: &str) {
        let mut scanner = scanner::Scanner::new(source);
        let token = scanner.scan_token();
        assert!(token.data.is_err());
    }
}
