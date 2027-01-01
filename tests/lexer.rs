//! Source text to tokens.

use brewscript::error::ErrorKind;
use brewscript::lexer::tokenize;
use brewscript::token::{Keyword, Position, Symbol, TokenKind};

fn kinds(source: &str) -> Vec<TokenKind> {
    tokenize(source).expect("source is valid").into_iter().map(|token| token.kind).collect()
}

fn failure(source: &str) -> (ErrorKind, usize, usize) {
    let error = tokenize(source).expect_err("source is invalid");
    (error.kind, error.position.line, error.position.column)
}

fn newlines(source: &str) -> usize {
    kinds(source).iter().filter(|kind| **kind == TokenKind::Newline).count()
}

fn name(text: &str) -> TokenKind {
    TokenKind::Name(text.into())
}

#[test]
fn an_empty_source_is_just_the_end() {
    assert_eq!(kinds(""), [TokenKind::End]);
}

#[test]
fn reads_a_declaration() {
    assert_eq!(
        kinds("pour ibu = 41.5"),
        [
            TokenKind::Keyword(Keyword::Pour),
            name("ibu"),
            TokenKind::Symbol(Symbol::Assign),
            TokenKind::Number(41.5),
            TokenKind::End,
        ]
    );
}

#[test]
fn a_name_that_starts_like_a_keyword_is_a_name() {
    assert_eq!(kinds("pouring _x1"), [name("pouring"), name("_x1"), TokenKind::End]);
}

#[test]
fn prefers_the_longest_symbol() {
    let symbols = [
        Symbol::LessEqual,
        Symbol::Less,
        Symbol::Equal,
        Symbol::Assign,
        Symbol::NotEqual,
        Symbol::GreaterEqual,
    ];
    let expected: Vec<_> =
        symbols.into_iter().map(TokenKind::Symbol).chain([TokenKind::End]).collect();
    assert_eq!(kinds("<= < == = != >="), expected);
}

#[test]
fn decodes_the_escapes_of_a_text() {
    assert_eq!(kinds(r#""a\n\t\"\\è""#), [TokenKind::Text("a\n\t\"\\è".into()), TokenKind::End]);
}

#[test]
fn ignores_comments_but_not_the_newline_after_them() {
    assert_eq!(kinds("a // pour b\nc"), [name("a"), TokenKind::Newline, name("c"), TokenKind::End]);
}

#[test]
fn a_carriage_return_is_just_a_space() {
    assert_eq!(kinds("a\r\nb"), [name("a"), TokenKind::Newline, name("b"), TokenKind::End]);
}

#[test]
fn newlines_do_not_count_inside_parentheses_and_brackets() {
    assert_eq!(newlines("f(\na,\n[\n1]\n)\n"), 1);
}

#[test]
fn newlines_count_again_inside_a_block_within_parentheses() {
    assert_eq!(newlines("(\n{\n}\n)"), 1);
}

#[test]
fn positions_count_characters_rather_than_bytes() {
    let tokens = tokenize("\"è\" x\n  y").unwrap();
    assert_eq!(tokens[1].position, Position { line: 1, column: 5 });
    assert_eq!(tokens[3].position, Position { line: 2, column: 3 });
}

#[test]
fn rejects_an_unknown_character() {
    assert_eq!(failure("a\n @"), (ErrorKind::UnexpectedCharacter('@'), 2, 2));
    assert_eq!(failure("!"), (ErrorKind::UnexpectedCharacter('!'), 1, 1));
}

#[test]
fn rejects_a_text_that_does_not_end_on_its_line() {
    assert_eq!(failure("x = \"abc\n\""), (ErrorKind::UnterminatedText, 1, 5));
    assert_eq!(failure("\"abc\\"), (ErrorKind::UnterminatedText, 1, 1));
}

#[test]
fn rejects_an_unknown_escape_where_it_is() {
    assert_eq!(failure(r#""ab\q""#), (ErrorKind::UnknownEscape('q'), 1, 4));
}

#[test]
fn rejects_malformed_numbers() {
    for source in ["5.", "1.2.3", "12abc", "1_000"] {
        assert_eq!(failure(source), (ErrorKind::InvalidNumber(source.into()), 1, 1));
    }
    assert_eq!(failure(".5"), (ErrorKind::UnexpectedCharacter('.'), 1, 1));
}

#[test]
fn rejects_a_number_too_large_to_represent() {
    let digits = "9".repeat(400);
    assert_eq!(failure(&digits).0, ErrorKind::InvalidNumber(digits));
}

#[test]
fn a_byte_order_mark_at_the_start_is_ignored() {
    let tokens = tokenize("\u{feff}a").unwrap();
    assert_eq!(tokens[0].kind, name("a"));
    assert_eq!(tokens[0].position, Position { line: 1, column: 1 });
}
