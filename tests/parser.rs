//! Source text to syntax tree, compared through a compact Lisp-like sketch.

use brewscript::ast::{Block, Expression, ExpressionKind, Statement, StatementKind};
use brewscript::error::ErrorKind;
use brewscript::parser::{MAX_NESTING, parse};
use brewscript::token::{Keyword, Symbol, TokenKind};

fn sketch(source: &str) -> String {
    block(&parse(source).expect("source is valid"))
}

fn block(statements: &Block) -> String {
    statements.iter().map(statement).collect::<Vec<_>>().join(" ")
}

fn statement(statement: &Statement) -> String {
    match &statement.kind {
        StatementKind::Pour { name, value } => format!("(pour {name} {})", expression(value)),
        StatementKind::Assign { name, value } => format!("(set {name} {})", expression(value)),
        StatementKind::Recipe(recipe) => {
            format!(
                "(recipe {} [{}] {})",
                recipe.name,
                recipe.parameters.join(" "),
                block(&recipe.body)
            )
        }
        StatementKind::Taste { branches, otherwise } => {
            let branches: Vec<_> = branches
                .iter()
                .map(|b| format!("[{} {}]", expression(&b.condition), block(&b.body)))
                .collect();
            let otherwise = otherwise.as_ref().map(|b| format!(" else {}", block(b)));
            format!("(taste {}{})", branches.join(" "), otherwise.unwrap_or_default())
        }
        StatementKind::Ferment { condition, body } => {
            format!("(ferment {} {})", expression(condition), block(body))
        }
        StatementKind::Serve(None) => "(serve)".into(),
        StatementKind::Serve(Some(value)) => format!("(serve {})", expression(value)),
        StatementKind::Block(body) => format!("{{{}}}", block(body)),
        StatementKind::Expression(value) => expression(value),
    }
}

fn expression(value: &Expression) -> String {
    let all = |items: &[Expression]| items.iter().map(expression).collect::<Vec<_>>().join(" ");
    match &value.kind {
        ExpressionKind::Number(number) => number.to_string(),
        ExpressionKind::Text(text) => format!("{text:?}"),
        ExpressionKind::Boolean(boolean) => boolean.to_string(),
        ExpressionKind::Empty => "empty".into(),
        ExpressionKind::Name(name) => name.to_string(),
        ExpressionKind::List(items) => format!("[{}]", all(items)),
        ExpressionKind::Unary { operator, operand } => {
            format!("({operator:?} {})", expression(operand))
        }
        ExpressionKind::Binary { operator, left, right } => {
            format!("({operator:?} {} {})", expression(left), expression(right))
        }
        ExpressionKind::Logical { operator, left, right } => {
            format!("({operator:?} {} {})", expression(left), expression(right))
        }
        ExpressionKind::Call { callee, arguments } => {
            format!("(call {} [{}])", expression(callee), all(arguments))
        }
        ExpressionKind::Index { target, index } => {
            format!("(at {} {})", expression(target), expression(index))
        }
    }
}

fn failure(source: &str) -> (ErrorKind, usize, usize) {
    let error = parse(source).expect_err("source is invalid");
    (error.kind, error.position.line, error.position.column)
}

fn unexpected(expected: &'static str, found: TokenKind) -> ErrorKind {
    ErrorKind::Unexpected { expected, found }
}

#[test]
fn multiplication_binds_tighter_than_addition() {
    assert_eq!(sketch("1 + 2 * 3 - 4"), "(Subtract (Add 1 (Multiply 2 3)) 4)");
}

#[test]
fn operators_of_the_same_level_associate_to_the_left() {
    assert_eq!(sketch("8 / 4 % 3"), "(Remainder (Divide 8 4) 3)");
}

#[test]
fn logic_binds_looser_than_comparisons() {
    assert_eq!(sketch("a or b and c < 1 == fresh"), "(Or a (And b (Equal (Less c 1) true)))");
}

#[test]
fn parentheses_override_precedence() {
    assert_eq!(sketch("(1 + 2) * 3"), "(Multiply (Add 1 2) 3)");
}

#[test]
fn unary_operators_apply_before_binary_ones_and_after_calls() {
    assert_eq!(sketch("-f(1) + 2"), "(Add (Negate (call f [1])) 2)");
    assert_eq!(sketch("not not stale"), "(Not (Not false))");
}

#[test]
fn calls_and_indexes_chain() {
    assert_eq!(sketch("f(1, \"a\")[0]()"), "(call (at (call f [1 \"a\"]) 0) [])");
}

#[test]
fn a_list_spans_lines_and_allows_a_trailing_comma() {
    assert_eq!(sketch("pour x = [\n 1,\n empty,\n]"), "(pour x [1 empty])");
}

#[test]
fn a_newline_ends_a_statement() {
    assert_eq!(sketch("a\n(b)\n\n-c\n"), "a b (Negate c)");
}

#[test]
fn an_expression_continues_after_an_operator_at_the_end_of_the_line() {
    assert_eq!(sketch("pour x =\n 1 +\n 2"), "(pour x (Add 1 2))");
}

#[test]
fn reads_a_recipe() {
    assert_eq!(
        sketch("recipe sum(a, b) {\n  serve a + b\n}"),
        "(recipe sum [a b] (serve (Add a b)))"
    );
    assert_eq!(sketch("recipe f() { serve }"), "(recipe f [] (serve))");
}

#[test]
fn reads_a_chain_of_tastes() {
    assert_eq!(
        sketch("taste (a) { 1 } otherwise taste b { 2 }\notherwise { 3 }"),
        "(taste [a 1] [b 2] else 3)"
    );
}

#[test]
fn a_taste_can_be_followed_by_another_statement() {
    assert_eq!(sketch("taste a { 1 }\n\nb"), "(taste [a 1]) b");
}

#[test]
fn reads_loops_assignments_and_bare_blocks() {
    assert_eq!(sketch("ferment a < 3 { a = a + 1 }"), "(ferment (Less a 3) (set a (Add a 1)))");
    assert_eq!(sketch("{ pour a = 1 }"), "{(pour a 1)}");
}

#[test]
fn two_statements_on_a_line_are_an_error() {
    assert_eq!(
        failure("a b"),
        (unexpected("the end of the line", TokenKind::Name("b".into())), 1, 3)
    );
}

#[test]
fn a_missing_piece_says_what_was_expected() {
    let end_of_line = TokenKind::Newline;
    assert_eq!(failure("pour = 1").0, unexpected("a name", TokenKind::Symbol(Symbol::Assign)));
    assert_eq!(failure("pour x 1").0, unexpected("'='", TokenKind::Number(1.0)));
    assert_eq!(failure("recipe f(1) {}").0, unexpected("a name", TokenKind::Number(1.0)));
    assert_eq!(failure("taste a\n{ }").0, unexpected("'{'", end_of_line));
    assert_eq!(failure("* 2").0, unexpected("a value", TokenKind::Symbol(Symbol::Star)));
    assert_eq!(failure("[1 2]").0, unexpected("',' or ']'", TokenKind::Number(2.0)));
    assert_eq!(failure("f(1 2)").0, unexpected("',' or ')'", TokenKind::Number(2.0)));
    assert_eq!(
        failure("otherwise { }").0,
        unexpected("a value", TokenKind::Keyword(Keyword::Otherwise))
    );
}

#[test]
fn an_unfinished_program_reports_its_end() {
    for source in ["f(1,", "recipe f() {\n", "1 +", "pour x =", "(1", "[1", "taste a {"] {
        let (kind, ..) = failure(source);
        assert!(
            matches!(kind, ErrorKind::Unexpected { found: TokenKind::End, .. }),
            "{source:?} gave {kind:?}"
        );
    }
}

#[test]
fn an_extra_closing_brace_is_an_error() {
    assert_eq!(failure("}"), (unexpected("a value", TokenKind::Symbol(Symbol::CloseBrace)), 1, 1));
}

#[test]
fn only_a_name_can_be_assigned() {
    assert_eq!(failure("list[0] = 1").0, ErrorKind::InvalidAssignment);
}

#[test]
fn serve_needs_a_recipe_around_it() {
    assert_eq!(failure("taste a {\n  serve 1\n}"), (ErrorKind::ServeOutsideRecipe, 2, 3));
    assert_eq!(failure("recipe f() { }\nserve 1").0, ErrorKind::ServeOutsideRecipe);
}

#[test]
fn parameters_have_different_names() {
    assert_eq!(failure("recipe f(a, a) { }"), (ErrorKind::RepeatedParameter("a".into()), 1, 13));
}

#[test]
fn the_position_of_an_operation_is_its_operator() {
    let program = parse("10 +  x").unwrap();
    let StatementKind::Expression(sum) = &program[0].kind else { panic!("not an expression") };
    assert_eq!(sum.position.column, 4);
}

#[test]
fn a_recipe_can_have_a_great_many_parameters() {
    let names: Vec<_> = (0..40_000).map(|n| format!("p{n}")).collect();
    let start = std::time::Instant::now();
    sketch(&format!("recipe f({}) {{ }}", names.join(",")));
    assert!(start.elapsed().as_secs() < 2, "took {:?}", start.elapsed());
}

#[test]
fn nesting_has_a_limit_in_every_construct() {
    let repeat = |open: &str, middle: &str, close: &str| {
        let times = MAX_NESTING * 50;
        format!("{}{middle}{}", open.repeat(times), close.repeat(times))
    };
    let sources = [
        repeat("(", "1", ")"),
        repeat("[", "1", "]"),
        repeat("-", "1", ""),
        repeat("not ", "1", ""),
        repeat("{", "1", "}"),
        repeat("f(", "1", ")"),
        repeat("taste a {", "1", "}"),
        repeat("", "1", " + 1"),
        repeat("", "f", "()"),
        repeat("", "f", "[0]"),
    ];
    for source in sources {
        assert_eq!(failure(&source).0, ErrorKind::NestedTooDeeply, "{}", &source[..20]);
    }
}

#[test]
fn reasonable_nesting_is_accepted() {
    assert_eq!(MAX_NESTING, 200, "docs/LANGUAGE.md says 200");
    let times = MAX_NESTING - 1;
    assert_eq!(sketch(&format!("{}1{}", "(".repeat(times), ")".repeat(times))), "1");
    assert!(sketch(&format!("1{}", " + 1".repeat(times))).starts_with("(Add (Add"));
}
