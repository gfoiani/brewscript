//! The `brewscript` command, from the outside.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

fn brewscript(arguments: &[&str], input: &str) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_brewscript"))
        .args(arguments)
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the command starts");
    // The command can end without reading its input: that is not a failure here.
    let _ = child.stdin.take().expect("stdin is piped").write_all(input.as_bytes());
    child.wait_with_output().expect("the command ends")
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

/// A program on disk, in a folder that Cargo reserves for the tests.
fn program(name: &str, source: impl AsRef<[u8]>) -> PathBuf {
    let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    fs::write(&path, source).expect("the program is written");
    path
}

#[test]
fn every_example_prints_what_its_out_file_says() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples");
    let mut checked = 0;
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|extension| extension != "brew") {
            continue;
        }
        let output = brewscript(&[path.to_str().unwrap()], "");
        let expected = fs::read_to_string(path.with_extension("out")).unwrap();
        assert_eq!(stderr(&output), "", "{}", path.display());
        assert_eq!(stdout(&output), expected, "{}", path.display());
        assert!(output.status.success());
        checked += 1;
    }
    assert!(checked >= 4, "only {checked} examples found");
}

#[test]
fn an_error_points_at_the_source() {
    let path = program("broken.brew", "pour a = 1\n\tcheers(hops)\n");
    let path = path.to_str().unwrap();
    let output = brewscript(&[path], "");
    assert_eq!(
        stderr(&output),
        format!(
            "error: 'hops' was never poured\n --> {path}:2:9\n  |\n2 | \tcheers(hops)\n  | \t       ^\n"
        )
    );
    assert_eq!(output.status.code(), Some(1));
}

#[test]
fn what_was_printed_before_an_error_is_kept() {
    let path = program("half.brew", "cheers(1)\n1 / 0");
    let output = brewscript(&[path.to_str().unwrap()], "");
    assert_eq!(stdout(&output), "1\n");
    assert_eq!(output.status.code(), Some(1));
}

#[test]
fn endless_recursion_does_not_crash_the_command() {
    let path = program("endless.brew", "recipe f() { f() }\nf()");
    let output = brewscript(&[path.to_str().unwrap()], "");
    assert!(stderr(&output).starts_with("error: too many nested calls"));
    assert_eq!(output.status.code(), Some(1));
}

#[test]
fn an_unreadable_file_is_reported() {
    let output = brewscript(&["missing.brew"], "");
    assert!(stderr(&output).starts_with("error: cannot read 'missing.brew': "));
    assert_eq!(output.status.code(), Some(1));

    let path = program("binary.brew", [0xff, 0xfe]);
    let output = brewscript(&[path.to_str().unwrap()], "");
    assert!(stderr(&output).contains("cannot read"));
}

#[test]
fn help_explains_the_usage() {
    for option in ["-h", "--help"] {
        let output = brewscript(&[option], "");
        assert!(stdout(&output).contains("Usage: brewscript [FILE]"), "{option}");
        assert!(output.status.success());
    }
}

#[test]
fn wrong_arguments_show_the_usage_and_fail() {
    for arguments in [&["--what"][..], &["a.brew", "b.brew"]] {
        let output = brewscript(arguments, "");
        assert!(stderr(&output).contains("Usage: brewscript [FILE]"), "{arguments:?}");
        assert_eq!(output.status.code(), Some(2));
    }
}

#[test]
fn the_interactive_mode_shows_values_and_remembers_names() {
    let output = brewscript(&[], "pour a = 20\na * 2\ncheers(\"hi\")\n");
    assert_eq!(stdout(&output), "> > 40\n> hi\n> \n");
    assert!(output.status.success());
}

#[test]
fn the_interactive_mode_waits_for_the_rest_of_a_block() {
    let output = brewscript(&[], "recipe f() {\n  serve 7\n}\nf()");
    assert_eq!(stdout(&output), "> | | > 7\n> \n");
}

#[test]
fn a_blank_line_can_be_part_of_a_block() {
    let output = brewscript(&[], "recipe f() {\n\n  serve 7\n}\nf()\n");
    assert_eq!(stderr(&output), "");
    assert_eq!(stdout(&output), "> | | | > 7\n> \n");
}

#[test]
fn two_blank_lines_give_up_on_an_unfinished_block() {
    let output = brewscript(&[], "recipe f() {\n\n\n1\n");
    assert!(stderr(&output).starts_with("error: expected '}'"), "{}", stderr(&output));
    assert_eq!(stdout(&output), "> | | > 1\n> \n");
}

#[test]
fn an_error_inside_an_earlier_recipe_shows_the_line_of_the_recipe() {
    let output = brewscript(&[], "recipe f() {\n  serve 1 / 0\n}\nf()\n");
    assert_eq!(
        stderr(&output),
        "error: division by zero\n --> <input>:2:11\n  |\n2 |   serve 1 / 0\n  |           ^\n"
    );
}

#[test]
fn the_interactive_mode_survives_an_error() {
    let output = brewscript(&[], "1 / 0\n2\n");
    assert!(stderr(&output).contains(" --> <input>:1:3"));
    assert_eq!(stdout(&output), "> > 2\n> \n");
    assert!(output.status.success());
}

#[test]
fn an_unfinished_block_at_the_end_of_the_input_is_reported() {
    let output = brewscript(&[], "recipe f() {");
    assert!(stderr(&output).starts_with("error: expected '}'"));
}

#[test]
fn the_version_is_the_one_of_the_package() {
    for flag in ["-V", "--version"] {
        let output = brewscript(&[flag], "");
        assert_eq!(stdout(&output), concat!("brewscript ", env!("CARGO_PKG_VERSION"), "\n"));
        assert!(output.status.success());
    }
}

#[test]
fn a_file_written_on_windows_runs() {
    let source =
        "pour a = 1\r\ntaste a > 1 {\r\n  cheers(1)\r\n}\r\notherwise {\r\n  cheers(2)\r\n}\r\n";
    let path = program("windows.brew", source);
    assert_eq!(stdout(&brewscript(&[path.to_str().unwrap()], "")), "2\n");
}
