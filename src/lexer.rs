//! Turns source text into tokens.

use std::iter::Peekable;
use std::str::Chars;

use crate::error::{BrewError, ErrorKind};
use crate::token::{Keyword, Position, Symbol, Token, TokenKind};

/// Splits `source` into tokens. The last one is always [`TokenKind::End`].
pub fn tokenize(source: &str) -> Result<Vec<Token>, BrewError> {
    // Some editors put an invisible byte order mark at the start of the file.
    tokenize_from(source.strip_prefix('\u{feff}').unwrap_or(source), 1)
}

/// Like [`tokenize`], for a piece of a longer text that starts at line `first_line`.
pub fn tokenize_from(source: &str, first_line: usize) -> Result<Vec<Token>, BrewError> {
    let mut lexer = Lexer::new(source, first_line);
    let mut tokens = Vec::new();
    loop {
        let token = lexer.next_token()?;
        let is_end = token.kind == TokenKind::End;
        tokens.push(token);
        if is_end {
            return Ok(tokens);
        }
    }
}

struct Lexer<'a> {
    characters: Peekable<Chars<'a>>,
    position: Position,
    /// The brackets still open: the innermost decides whether a newline counts.
    open: Vec<Symbol>,
}

impl<'a> Lexer<'a> {
    fn new(source: &'a str, line: usize) -> Self {
        Self {
            characters: source.chars().peekable(),
            position: Position { line, column: 1 },
            open: Vec::new(),
        }
    }

    fn next_token(&mut self) -> Result<Token, BrewError> {
        self.skip_blanks();
        let position = self.position;
        let kind = match self.advance() {
            None => TokenKind::End,
            Some('\n') => TokenKind::Newline,
            Some('"') => self.text(position)?,
            Some(first) if first.is_ascii_digit() => self.number(first, position)?,
            Some(first) if starts_name(first) => self.word(first),
            Some(first) => self.symbol(first, position)?,
        };
        Ok(Token { kind, position })
    }

    fn advance(&mut self) -> Option<char> {
        let character = self.characters.next()?;
        self.position = match character {
            '\n' => Position { line: self.position.line + 1, column: 1 },
            _ => Position { column: self.position.column + 1, ..self.position },
        };
        Some(character)
    }

    fn skip_blanks(&mut self) {
        while let Some(&character) = self.characters.peek() {
            match character {
                '\n' if self.newline_counts() => return,
                '/' if self.at_comment() => self.skip_line(),
                _ if character.is_whitespace() => {
                    self.advance();
                }
                _ => return,
            }
        }
    }

    fn newline_counts(&self) -> bool {
        matches!(self.open.last(), None | Some(Symbol::OpenBrace))
    }

    fn at_comment(&self) -> bool {
        let mut ahead = self.characters.clone();
        ahead.next() == Some('/') && ahead.next() == Some('/')
    }

    fn skip_line(&mut self) {
        while self.characters.peek().is_some_and(|character| *character != '\n') {
            self.advance();
        }
    }

    /// Appends to `text` every following character that satisfies `belongs`.
    fn take_while(&mut self, mut text: String, belongs: impl Fn(char) -> bool) -> String {
        while let Some(&character) = self.characters.peek() {
            if !belongs(character) {
                break;
            }
            text.push(character);
            self.advance();
        }
        text
    }

    fn word(&mut self, first: char) -> TokenKind {
        let word = self.take_while(first.into(), continues_name);
        match Keyword::from_spelling(&word) {
            Some(keyword) => TokenKind::Keyword(keyword),
            None => TokenKind::Name(word.into()),
        }
    }

    /// Reads everything glued to the number, so that `12abc` is one error and not two
    /// tokens that fail later with a more confusing message.
    fn number(&mut self, first: char, start: Position) -> Result<TokenKind, BrewError> {
        let text = self.take_while(first.into(), |c| c == '.' || continues_name(c));
        parse_number(&text)
            .map(TokenKind::Number)
            .ok_or_else(|| ErrorKind::InvalidNumber(text).at(start))
    }

    fn text(&mut self, start: Position) -> Result<TokenKind, BrewError> {
        let mut text = String::new();
        loop {
            let position = self.position;
            match self.advance() {
                None | Some('\n') => return Err(ErrorKind::UnterminatedText.at(start)),
                Some('"') => return Ok(TokenKind::Text(text.into())),
                Some('\\') => text.push(self.escape(start, position)?),
                Some(character) => text.push(character),
            }
        }
    }

    fn escape(&mut self, start: Position, backslash: Position) -> Result<char, BrewError> {
        match self.advance() {
            Some('n') => Ok('\n'),
            Some('t') => Ok('\t'),
            Some('"') => Ok('"'),
            Some('\\') => Ok('\\'),
            None | Some('\n') => Err(ErrorKind::UnterminatedText.at(start)),
            Some(other) => Err(ErrorKind::UnknownEscape(other).at(backslash)),
        }
    }

    fn symbol(&mut self, first: char, start: Position) -> Result<TokenKind, BrewError> {
        let symbol = self
            .two_character_symbol(first)
            .or_else(|| Symbol::from_spelling(first.encode_utf8(&mut [0; 4])))
            .ok_or_else(|| ErrorKind::UnexpectedCharacter(first).at(start))?;
        self.track_brackets(symbol);
        Ok(TokenKind::Symbol(symbol))
    }

    fn two_character_symbol(&mut self, first: char) -> Option<Symbol> {
        let second = *self.characters.peek()?;
        let symbol = Symbol::from_spelling(&String::from_iter([first, second]))?;
        self.advance();
        Some(symbol)
    }

    /// Mismatched brackets are left to the parser, which can say what it expected.
    fn track_brackets(&mut self, symbol: Symbol) {
        match symbol {
            Symbol::OpenParen | Symbol::OpenBracket | Symbol::OpenBrace => self.open.push(symbol),
            Symbol::CloseParen | Symbol::CloseBracket | Symbol::CloseBrace => {
                self.open.pop();
            }
            _ => {}
        }
    }
}

fn starts_name(character: char) -> bool {
    character == '_' || character.is_alphabetic()
}

fn continues_name(character: char) -> bool {
    character == '_' || character.is_alphanumeric()
}

/// Reads `12` or `0.23`, the only two shapes of number in the language.
pub fn parse_number(text: &str) -> Option<f64> {
    let is_digits = |part: &str| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
    let well_formed = match text.split_once('.') {
        Some((whole, decimals)) => is_digits(whole) && is_digits(decimals),
        None => is_digits(text),
    };
    if !well_formed {
        return None;
    }
    text.parse().ok().filter(|number: &f64| number.is_finite())
}
