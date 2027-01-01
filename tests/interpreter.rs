//! What programs print, and how they fail.

use brewscript::error::{BrewError, ErrorKind};
use brewscript::interpreter::Interpreter;
use brewscript::parser::parse;
use brewscript::stack::with_deep_stack;

fn run(source: &str) -> Result<String, BrewError> {
    let program = parse(source)?;
    let mut interpreter = Interpreter::new(Vec::new());
    interpreter.run(&program)?;
    Ok(String::from_utf8(interpreter.output().clone()).expect("output is UTF-8"))
}

#[track_caller]
fn prints(source: &str, expected: &str) {
    assert_eq!(run(source).expect("program runs"), format!("{expected}\n"));
}

/// Evaluates one expression through `cheers`.
#[track_caller]
fn gives(expression: &str, expected: &str) {
    prints(&format!("cheers({expression})"), expected);
}

#[track_caller]
fn fails(source: &str, expected: &str) {
    let error = run(source).expect_err("program fails");
    assert_eq!(error.to_string(), expected);
}

mod values {
    use super::*;

    #[test]
    fn cheers_separates_its_arguments_with_spaces() {
        prints(
            "cheers(\"IBU:\", 40, fresh, stale, empty)\ncheers()",
            "IBU: 40 fresh stale empty\n",
        );
    }

    #[test]
    fn texts_are_quoted_only_inside_lists() {
        gives(r#""a", ["a", 1, [empty]]"#, r#"a ["a", 1, [empty]]"#);
    }

    #[test]
    fn recipes_show_their_name() {
        prints("recipe ibu() { }\ncheers(ibu, size)", "<recipe ibu> <recipe size>");
    }

    #[test]
    fn numbers_have_no_useless_decimals() {
        gives("3.0, 0.5, 1 / 4, 0 * -1", "3 0.5 0.25 0");
    }
}

mod operators {
    use super::*;

    #[test]
    fn arithmetic_works() {
        gives("1 + 2 * 3 - 4 / 2, 7 % 3, -(2 - 5)", "5 1 3");
    }

    #[test]
    fn the_remainder_takes_the_sign_of_the_first_number() {
        gives("7 % -3, -7 % 3, -6 % 3, 7.5 % 2, 7 % 0.5, 1 % 0.3 > 0.09", "1 -1 0 1.5 0 fresh");
        // 2^60 and 10^300: past the point where whole numbers can take the short way.
        gives("1152921504606846976 % 1000", "976");
        gives(&format!("1{} % 7 < 7", "0".repeat(300)), "fresh");
        fails("5 % (1 - 1)", "1:3: division by zero");
    }

    #[test]
    fn plus_joins_texts_and_lists() {
        gives(r#""ho" + "ps", [1] + [2, 3]"#, "hops [1, 2, 3]");
    }

    #[test]
    fn comparisons_work_on_numbers_and_texts() {
        gives("1 < 2, 2 <= 1, 2 > 1, 1 >= 1", "fresh stale fresh fresh");
        gives(r#""ale" < "ipa", "b" > "c""#, "fresh stale");
    }

    #[test]
    fn equality_compares_contents_and_never_mixes_kinds() {
        gives(r#"[1, ["a"]] == [1, ["a"]], [1] == [1, 2]"#, "fresh stale");
        gives(r#"1 == "1", empty == empty, empty != stale"#, "stale fresh fresh");
        gives("size == size, size == text", "fresh stale");
    }

    #[test]
    fn a_recipe_equals_only_itself() {
        prints("recipe a() { }\nrecipe b() { }\ncheers(a == a, a == b)", "fresh stale");
    }

    #[test]
    fn two_closures_from_the_same_maker_are_different() {
        prints("recipe make() {\n recipe f() { }\n serve f\n}\ncheers(make() == make())", "stale");
    }

    #[test]
    fn logic_stops_at_the_deciding_operand() {
        gives("stale and missing, fresh or missing", "stale fresh");
        gives("fresh and stale, stale or fresh, not fresh", "stale fresh stale");
    }

    #[test]
    fn nothing_is_converted_implicitly() {
        fails(
            "cheers(\"IBU: \" + 40)",
            "1:16: '+' does not work between text and number: convert with text()",
        );
        fails("fresh - 1", "1:7: '-' does not work between boolean and number");
        fails("1 < \"2\"", "1:3: '<' does not work between number and text");
        fails("-\"a\"", "1:1: '-' does not work on text");
        fails("not 1", "1:1: 'not' needs fresh or stale, found number");
        fails("1 and fresh", "1:3: 'and' needs fresh or stale, found number");
        fails("stale or 1", "1:7: 'or' needs fresh or stale, found number");
    }

    #[test]
    fn impossible_arithmetic_is_an_error() {
        fails("1 / 0", "1:3: division by zero");
        fails("1 % 0", "1:3: division by zero");
        let huge = format!("1{}", "0".repeat(300));
        assert_eq!(run(&format!("{huge} * {huge}")).unwrap_err().kind, ErrorKind::NumberTooLarge);
    }
}

mod variables {
    use super::*;

    #[test]
    fn a_block_shadows_without_touching_the_outer_scope() {
        prints("pour a = 1\n{\n pour a = 2\n cheers(a)\n}\ncheers(a)", "2\n1");
    }

    #[test]
    fn a_block_can_assign_to_the_outer_scope() {
        prints("pour a = 1\n{ a = a + 1 }\ncheers(a)", "2");
    }

    #[test]
    fn every_kind_of_block_opens_a_scope() {
        for block in [
            "taste fresh { pour a = 2 }",
            "taste stale { } otherwise { pour a = 2 }",
            "pour go = fresh\nferment go {\n pour a = 2\n go = stale\n}",
        ] {
            prints(&format!("pour a = 1\n{block}\ncheers(a)"), "1");
        }
    }

    #[test]
    fn pouring_again_in_the_same_scope_replaces() {
        prints("pour a = 1\npour a = a + 1\ncheers(a)", "2");
    }

    #[test]
    fn unknown_names_are_errors() {
        fails("cheers(hops)", "1:8: 'hops' was never poured");
        fails("\nhops = 1", "2:1: 'hops' was never poured");
        fails("{ pour a = 1 }\na", "2:1: 'a' was never poured");
    }
}

mod control_flow {
    use super::*;

    #[test]
    fn taste_runs_only_the_first_matching_branch() {
        let source = |n: i32| {
            format!(
                "taste {n} < 10 {{ cheers(\"low\") }} otherwise taste {n} < 20 {{ cheers(\"mid\") }} \
                 otherwise {{ cheers(\"high\") }}"
            )
        };
        prints(&source(5), "low");
        prints(&source(15), "mid");
        prints(&source(25), "high");
    }

    #[test]
    fn taste_without_otherwise_can_do_nothing() {
        prints("taste stale { cheers(1) }\ncheers(2)", "2");
    }

    #[test]
    fn ferment_repeats_while_the_condition_is_fresh() {
        prints("pour i = 0\nferment i < 3 {\n cheers(i)\n i = i + 1\n}", "0\n1\n2");
    }

    #[test]
    fn conditions_must_be_booleans() {
        fails("taste 1 { }", "1:7: 'taste' needs fresh or stale, found number");
        fails("ferment empty { }", "1:9: 'ferment' needs fresh or stale, found empty");
    }
}

mod recipes {
    use super::*;

    #[test]
    fn a_recipe_serves_its_result() {
        prints("recipe sum(a, b) { serve a + b }\ncheers(sum(1, 2))", "3");
    }

    #[test]
    fn a_recipe_without_serve_gives_empty() {
        prints("recipe f() { 1 }\nrecipe g() { serve }\ncheers(f(), g())", "empty empty");
    }

    #[test]
    fn serve_leaves_loops_and_blocks_at_once() {
        prints(
            "recipe f() {\n pour i = 0\n ferment fresh {\n  i = i + 1\n  taste i == 3 { serve i }\n }\n}\ncheers(f())",
            "3",
        );
    }

    #[test]
    fn recursion_works() {
        prints(
            "recipe fib(n) {\n taste n < 2 { serve n }\n serve fib(n - 1) + fib(n - 2)\n}\ncheers(fib(15))",
            "610",
        );
    }

    #[test]
    fn every_call_of_a_closure_maker_has_its_own_state() {
        prints(
            "recipe tap() {\n pour pints = 0\n recipe fill() {\n  pints = pints + 1\n  serve pints\n }\n serve fill\n}\n\
             pour a = tap()\npour b = tap()\na()\na()\ncheers(a(), b())",
            "3 1",
        );
    }

    #[test]
    fn scopes_are_lexical_rather_than_dynamic() {
        prints(
            "pour x = \"outer\"\nrecipe show() { cheers(x) }\n{\n pour x = \"inner\"\n show()\n}",
            "outer",
        );
    }

    #[test]
    fn a_parameter_is_local() {
        prints("pour a = 1\nrecipe f(a) { a = 2 }\nf(5)\ncheers(a)", "1");
    }

    #[test]
    fn recipes_travel_as_values() {
        prints(
            "recipe twice(f, x) { serve f(f(x)) }\nrecipe inc(x) { serve x + 1 }\ncheers(twice(inc, 0))",
            "2",
        );
    }

    #[test]
    fn wrong_calls_are_errors() {
        fails("recipe f(a) { }\nf()", "2:2: 'f' takes 1 argument, found 0");
        fails("recipe f() { }\nf(1, 2)", "2:2: 'f' takes 0 arguments, found 2");
        fails("size()", "1:5: 'size' takes 1 argument, found 0");
        fails("3(1)", "1:2: only a recipe can be called, this is number");
    }

    #[test]
    fn endless_recursion_is_an_error_rather_than_a_crash() {
        let sources = [
            "recipe f() { f() }\nf()",
            "recipe f(x) {\n taste fresh { { { serve [1 + f(x)] } } }\n}\nf(1)",
        ];
        for source in sources {
            with_deep_stack(|| {
                assert_eq!(run(source).unwrap_err().kind, ErrorKind::EvaluationTooDeep)
            });
        }
    }

    #[test]
    fn thousands_of_recursive_calls_are_fine() {
        let source = "recipe down(n) {\n taste n == 0 { serve \"done\" }\n serve down(n - 1)\n}\ncheers(down(3000))";
        assert_eq!(with_deep_stack(move || run(source).unwrap()), "done\n");
    }
}

mod lists_and_texts {
    use super::*;

    #[test]
    fn indexes_start_at_zero() {
        gives(r#"[10, 20][1], "birra è"[6], [[1, 2]][0][1]"#, "20 è 2");
    }

    #[test]
    fn invalid_indexes_are_errors() {
        fails("[1][1]", "1:4: index 1 is not valid: the size is 1");
        fails("[1][-1]", "1:4: index -1 is not valid: the size is 1");
        fails("\"ab\"[0.5]", "1:5: index 0.5 is not valid: the size is 2");
        fails("[1][\"0\"]", "1:4: an index is a number, found text");
        fails("1[0]", "1:2: only a list or a text has an index, this is number");
    }

    #[test]
    fn add_leaves_the_original_list_alone() {
        prints("pour a = [1]\npour b = add(a, 2)\ncheers(a, b)", "[1] [1, 2]");
    }

    #[test]
    fn a_bottomless_list_is_an_error_rather_than_a_crash() {
        let source = "pour x = []\nferment fresh { x = [x] }";
        assert_eq!(run(source).unwrap_err().kind, ErrorKind::ListTooDeep);
    }
}

/// Lists and texts grow without being copied when nobody can tell the difference.
mod growth {
    use super::*;

    #[test]
    fn growing_a_variable_leaves_its_other_names_alone() {
        prints(
            "pour a = [1]\npour b = a\na = add(a, 2)\na = a + [3]\ncheers(a, b)",
            "[1, 2, 3] [1]",
        );
        prints("pour a = \"x\"\npour b = a\na = a + \"y\"\ncheers(a, b)", "xy x");
        prints("pour a = [1]\npour b = [a]\na = add(a, 2)\ncheers(a, b)", "[1, 2] [[1]]");
    }

    #[test]
    fn a_literal_is_new_every_time_it_is_evaluated() {
        prints(
            "recipe f() {\n pour t = \"a\"\n t = t + \"b\"\n serve t\n}\nf()\ncheers(f())",
            "ab",
        );
    }

    #[test]
    fn a_variable_can_be_added_to_itself() {
        prints(
            "pour a = [1, 2]\na = a + a\na = add(a, a)\ncheers(a)",
            "[1, 2, 1, 2, [1, 2, 1, 2]]",
        );
    }

    #[test]
    fn the_old_value_is_read_before_the_addition_runs() {
        prints(
            "pour a = [1]\nrecipe f() {\n a = [8, 9]\n serve 2\n}\na = add(a, f())\ncheers(a)",
            "[1, 2]",
        );
        prints("pour n = 1\nrecipe f() {\n n = 50\n serve 2\n}\nn = n + f()\ncheers(n)", "3");
    }

    #[test]
    fn a_program_can_replace_add() {
        prints(
            "recipe add(a, b) { serve \"mine\" }\npour a = [1]\na = add(a, 2)\ncheers(a)",
            "mine",
        );
    }

    #[test]
    fn a_failed_growth_changes_nothing() {
        let mut interpreter = Interpreter::new(Vec::new());
        interpreter.run(&parse("pour a = [1]").unwrap()).unwrap();
        for source in ["a = add(a, missing)", "a = a + 1", "a = a + \"b\""] {
            interpreter.run(&parse(source).unwrap()).unwrap_err();
        }
        assert_eq!(interpreter.run(&parse("a").unwrap()).unwrap().to_string(), "[1]");
    }

    #[test]
    fn errors_are_the_same_as_without_growth() {
        fails("pour a = 1\na = add(a, 2)", "2:8: 'add' needs a list, found number");
        fails(
            "pour a = \"x\"\na = a + 1",
            "2:7: '+' does not work between text and number: convert with text()",
        );
        fails("a = a + 1", "1:5: 'a' was never poured");
    }

    #[test]
    fn a_captured_variable_grows_too() {
        prints(
            "recipe make() {\n pour items = []\n recipe push(x) {\n  items = add(items, x)\n  serve items\n }\n serve push\n}\n\
             pour push = make()\npour first = push(1)\npush(2)\ncheers(first, push(3))",
            "[1] [1, 2, 3]",
        );
    }

    #[test]
    fn building_a_long_list_takes_linear_time() {
        let start = std::time::Instant::now();
        let source = "pour a = []\npour t = \"\"\npour i = 0\nferment i < 100000 {\n\
                      a = add(a, i)\n t = t + \"x\"\n i = i + 1\n}\ncheers(size(a), size(t))";
        prints(source, "100000 100000");
        assert!(start.elapsed().as_secs() < 5, "took {:?}", start.elapsed());
    }
}

/// Names are resolved before running, but must behave as if scopes filled up meanwhile.
mod late_names {
    use super::*;

    #[test]
    fn a_recipe_sees_a_name_poured_after_its_definition() {
        prints(
            "pour x = \"outer\"\n{\n recipe show() { cheers(x) }\n show()\n pour x = \"inner\"\n show()\n}",
            "outer\ninner",
        );
    }

    #[test]
    fn a_recipe_assigns_to_the_closest_name_poured_so_far() {
        prints(
            "pour x = 0\n{\n recipe set(v) { x = v }\n set(1)\n pour x = 5\n set(2)\n cheers(x)\n}\ncheers(x)",
            "2\n1",
        );
    }

    #[test]
    fn local_recipes_can_call_each_other() {
        prints(
            "recipe main() {\n recipe even(n) {\n  taste n == 0 { serve fresh }\n  serve odd(n - 1)\n }\n\
             recipe odd(n) {\n  taste n == 0 { serve stale }\n  serve even(n - 1)\n }\n serve even(10)\n}\ncheers(main())",
            "fresh",
        );
    }

    #[test]
    fn a_value_poured_from_its_own_name_uses_the_outer_one() {
        prints("pour a = 1\n{\n pour a = a + 1\n cheers(a)\n}\ncheers(a)", "2\n1");
    }

    #[test]
    fn every_turn_of_a_loop_has_new_variables() {
        prints(
            "pour all = []\npour i = 0\nferment i < 3 {\n pour mine = i\n recipe get() { serve mine }\n\
             all = add(all, get)\n i = i + 1\n}\ncheers(all[0](), all[1](), all[2]())",
            "0 1 2",
        );
    }

    #[test]
    fn captures_pass_through_recipes_that_do_not_use_them() {
        prints(
            "recipe a(x) {\n recipe b() {\n  recipe c() {\n   x = x + 1\n   serve x\n  }\n  serve c\n }\n serve b()\n}\n\
             pour c = a(1)\nc()\ncheers(c())",
            "3",
        );
    }

    #[test]
    fn a_parameter_can_be_poured_again() {
        prints("recipe f(a) {\n pour a = a * 2\n serve a\n}\ncheers(f(4))", "8");
    }
}

mod resources {
    use super::*;

    #[test]
    fn a_list_that_keeps_doubling_is_an_error() {
        let source = "pour x = [1]\nferment fresh { x = [x, x] }";
        assert_eq!(run(source).unwrap_err().kind, ErrorKind::ValueTooLarge);
        let source = "pour x = [1]\nferment size(x) < 20000000 { x = x + x }";
        assert_eq!(run(source).unwrap_err().kind, ErrorKind::ValueTooLarge);
    }

    #[test]
    fn a_text_that_keeps_doubling_is_an_error() {
        let source = "pour x = \"a\"\nferment size(x) < 20000000 { x = x + x }";
        assert_eq!(run(source).unwrap_err().kind, ErrorKind::ValueTooLarge);
    }

    #[test]
    fn a_deep_list_within_the_limit_works() {
        let source = "pour x = []\npour i = 1\nferment i < 1000 {\n x = [x]\n i = i + 1\n}\n\
                      cheers(size(text(x)), x == x)";
        with_deep_stack(|| prints(source, "2000 fresh"));
    }

    /// Runs on the small stack of a test thread, where a recursive release would abort.
    #[test]
    fn a_long_chain_of_closures_is_released_without_recursion() {
        let source = "pour last = empty\n\
                      recipe link(previous) {\n recipe next() { serve previous }\n last = next\n next = 0\n}\n\
                      pour i = 0\nferment i < 50000 {\n link([last])\n i = i + 1\n}\n\
                      last = 0\ncheers(\"released\")";
        prints(source, "released");
    }
}

mod builtins {
    use super::*;

    #[test]
    fn every_builtin_checks_how_many_arguments_it_gets() {
        for name in ["text", "number", "round", "size", "add", "kind"] {
            let kind = run(&format!("{name}()")).unwrap_err().kind;
            assert!(matches!(kind, ErrorKind::WrongArgumentCount { found: 0, .. }), "{name}");
        }
    }

    #[test]
    fn size_counts_items_and_characters() {
        gives(r#"size([1, 2]), size("è"), size([])"#, "2 1 0");
        fails("size(1)", "1:5: 'size' needs a list or a text, found number");
    }

    #[test]
    fn text_converts_any_value() {
        gives(r#"text(1) + text(fresh) + text("a") + text([1])"#, "1fresha[1]");
    }

    #[test]
    fn number_reads_what_the_language_reads() {
        gives(
            r#"number("41.5"), number(" -3 "), number("5."), number("nan"), number("")"#,
            "41.5 -3 empty empty empty",
        );
        fails("number(1)", "1:7: 'number' needs a text, found number");
    }

    #[test]
    fn round_goes_away_from_zero_on_halves() {
        gives(
            "round(2.5, 0), round(-2.5, 0), round(41.400000000000006, 2), round(-0.4, 0)",
            "3 -3 41.4 0",
        );
    }

    #[test]
    fn round_keeps_numbers_without_decimals_as_they_are() {
        let huge = format!("1{}", "0".repeat(300));
        gives(&format!("round({huge}, 15) == {huge}"), "fresh");
    }

    #[test]
    fn round_wants_a_sensible_number_of_digits() {
        for digits in ["-1", "16", "0.5"] {
            let kind = run(&format!("round(1, {digits})")).unwrap_err().kind;
            assert!(matches!(kind, ErrorKind::WrongArgument { recipe: "round", .. }), "{digits}");
        }
        fails("round(1, 16)", "1:6: 'round' needs 0 to 15 digits, found 16");
        fails("round(1, \"2\")", "1:6: 'round' needs 0 to 15 digits, found text");
        fails("round(\"1\", 1)", "1:6: 'round' needs a number, found text");
    }

    #[test]
    fn kind_names_every_kind() {
        gives(
            r#"kind(1), kind(""), kind(fresh), kind(empty), kind([]), kind(kind)"#,
            "number text boolean empty list recipe",
        );
    }

    #[test]
    fn add_wants_a_list() {
        fails("add(1, 2)", "1:4: 'add' needs a list, found number");
    }
}

mod state {
    use super::*;

    #[test]
    fn names_survive_from_one_run_to_the_next_even_after_an_error() {
        let mut interpreter = Interpreter::new(Vec::new());
        interpreter.run(&parse("pour a = 1").unwrap()).unwrap();
        interpreter.run(&parse("a = 2\nmissing").unwrap()).unwrap_err();
        let value = interpreter.run(&parse("a + 1").unwrap()).unwrap();
        assert_eq!(value.to_string(), "3");
    }

    #[test]
    fn a_failing_output_is_reported() {
        let mut full: [u8; 1] = [0];
        let mut interpreter = Interpreter::new(&mut full[..]);
        let error = interpreter.run(&parse("cheers(12345)").unwrap()).unwrap_err();
        assert!(matches!(error.kind, ErrorKind::Output(_)));
    }
}
