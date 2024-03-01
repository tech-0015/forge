//! The `forge` command.
//!
//! Argument handling is written out by hand rather than pulled from a crate:
//! the surface is three subcommands, and the workspace takes no third-party
//! dependencies. Every subcommand reads its build files from standard input as
//! `package<TAB>path` pairs would be too clever — instead a package and its
//! text are passed as `--package NAME --file TEXT` pairs, which keeps the
//! binary usable without touching the filesystem.

use std::process::ExitCode;

const USAGE: &str = "\
forge — a hermetic build orchestrator

usage:
    forge plan    --package NAME --source TEXT [...]   print the resolved targets
    forge order   --package NAME --source TEXT [...]   print the action order
    forge build   --package NAME --source TEXT [...]   run the build and report
    forge version                                      print the version

Each --package must be followed by a --source giving that package's build
file. A package at the workspace root is named with an empty string.
";

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    match run(&arguments) {
        Ok(output) => {
            print!("{output}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("forge: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run(arguments: &[String]) -> forge_core::Result<String> {
    let Some(command) = arguments.first() else {
        return Ok(USAGE.to_owned());
    };
    match command.as_str() {
        "help" | "--help" | "-h" => Ok(USAGE.to_owned()),
        "version" | "--version" => Ok(format!("forge {}\n", env!("CARGO_PKG_VERSION"))),
        "plan" => {
            let sources = parse_sources(&arguments[1..])?;
            let borrowed = borrow(&sources);
            let resolution = forge::plan(&borrowed)?;
            let mut output = String::new();
            for target in resolution.targets() {
                let produced = resolution
                    .output_of(target)
                    .map(|path| path.as_str())
                    .unwrap_or("-");
                output.push_str(&format!("{target}\t{produced}\n"));
            }
            Ok(output)
        }
        "order" => {
            let sources = parse_sources(&arguments[1..])?;
            let borrowed = borrow(&sources);
            let resolution = forge::plan(&borrowed)?;
            let order = resolution.graph().topological_order()?;
            let mut output = String::new();
            for action in order.iter() {
                let rule = resolution
                    .graph()
                    .action(action)
                    .map(forge::Action::rule)
                    .unwrap_or("?");
                output.push_str(&format!("{action}\t{rule}\n"));
            }
            Ok(output)
        }
        "build" => {
            let sources = parse_sources(&arguments[1..])?;
            let borrowed = borrow(&sources);
            let summary = forge::build(&borrowed)?;
            let mut output = String::new();
            for (label, count) in summary.count_by_label() {
                output.push_str(&format!("{label}\t{count}\n"));
            }
            for diagnostic in summary.diagnostics() {
                output.push_str(&format!("{diagnostic}\n"));
            }
            output.push_str(&format!(
                "result\t{}\n",
                if summary.is_success() { "ok" } else { "failed" }
            ));
            Ok(output)
        }
        other => Err(forge_core::Error::invalid_input(format!(
            "unknown command {other:?}; try 'forge help'"
        ))),
    }
}

/// Read `--package NAME --source TEXT` pairs.
fn parse_sources(arguments: &[String]) -> forge_core::Result<Vec<(String, String)>> {
    let mut sources = Vec::new();
    let mut index = 0;
    while index < arguments.len() {
        let package = expect_flag(arguments, index, "--package")?;
        let source = expect_flag(arguments, index + 2, "--source")?;
        sources.push((package, source));
        index += 4;
    }
    Ok(sources)
}

fn expect_flag(arguments: &[String], index: usize, flag: &str) -> forge_core::Result<String> {
    let found = arguments
        .get(index)
        .ok_or_else(|| forge_core::Error::invalid_input(format!("expected {flag}")))?;
    if found != flag {
        return Err(forge_core::Error::invalid_input(format!(
            "expected {flag}, found {found:?}"
        )));
    }
    arguments
        .get(index + 1)
        .cloned()
        .ok_or_else(|| forge_core::Error::invalid_input(format!("{flag} needs a value")))
}

fn borrow(sources: &[(String, String)]) -> Vec<(&str, &str)> {
    sources
        .iter()
        .map(|(package, text)| (package.as_str(), text.as_str()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| (*value).to_owned()).collect()
    }

    #[test]
    fn no_arguments_prints_the_usage() {
        assert!(run(&[]).unwrap().starts_with("forge —"));
    }

    #[test]
    fn help_prints_the_usage() {
        assert!(run(&args(&["help"])).unwrap().contains("usage:"));
        assert!(run(&args(&["--help"])).unwrap().contains("usage:"));
    }

    #[test]
    fn version_prints_the_package_version() {
        assert_eq!(
            run(&args(&["version"])).unwrap(),
            format!("forge {}\n", env!("CARGO_PKG_VERSION"))
        );
    }

    #[test]
    fn an_unknown_command_is_rejected() {
        assert!(run(&args(&["frobnicate"])).is_err());
    }

    #[test]
    fn plan_lists_targets_and_their_outputs() {
        let output = run(&args(&[
            "plan",
            "--package",
            "app",
            "--source",
            "target \"bin\" { rule = \"cc\" }",
        ]))
        .unwrap();
        assert_eq!(output, "//app:bin\tforge-out/app/bin\n");
    }

    #[test]
    fn order_lists_actions_in_dependency_order() {
        let output = run(&args(&[
            "order",
            "--package",
            "lib",
            "--source",
            "target \"util\" { rule = \"cc_library\" }",
            "--package",
            "app",
            "--source",
            "target \"bin\" { rule = \"cc_binary\" deps = [\"//lib:util\"] }",
        ]))
        .unwrap();
        let lines: Vec<&str> = output.lines().collect();
        assert_eq!(lines.len(), 2);
        assert!(lines[0].ends_with("cc_library"));
        assert!(lines[1].ends_with("cc_binary"));
    }

    #[test]
    fn build_reports_a_successful_result() {
        let output = run(&args(&[
            "build",
            "--package",
            "app",
            "--source",
            "target \"bin\" { rule = \"cc\" }",
        ]))
        .unwrap();
        assert!(output.contains("result\tok"));
        assert!(output.contains("finished\t1"));
    }

    #[test]
    fn a_missing_source_flag_is_rejected() {
        assert!(run(&args(&["plan", "--package", "app"])).is_err());
    }

    #[test]
    fn a_misspelled_flag_is_rejected() {
        assert!(run(&args(&["plan", "--pkg", "app", "--source", "x"])).is_err());
    }

    #[test]
    fn a_build_file_that_does_not_parse_is_reported() {
        assert!(run(&args(&[
            "plan",
            "--package",
            "app",
            "--source",
            "target bin {"
        ]))
        .is_err());
    }

    #[test]
    fn planning_nothing_produces_nothing() {
        assert_eq!(run(&args(&["plan"])).unwrap(), "");
    }
}
