#[cfg(test)]
#[path = "main_test.rs"]
mod tests;

mod commands;
mod logging;
mod openrouter;

use std::{
    env,
    path::PathBuf,
    process::{Command, ExitCode},
};
use std::{
    io::{self, BufReader},
    process::{ExitStatus, Stdio},
    thread,
};

use clap::{CommandFactory, Parser, Subcommand, ValueEnum};
use clap_complete::{Shell, generate};

#[derive(Parser)]
#[command(name = "g")]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Run prioritized WIP actions, subject to the configured batch limit.
    Batch {
        /// Print the final overview without executing commands or opening files.
        #[arg(short = 'd', long)]
        dry_run: bool,
        /// Include newer inputs; repeat to include OK commands and unchanged inputs.
        #[arg(short = 'v', long, action = clap::ArgAction::Count)]
        verbose: u8,
        /// Show highest-priority actions last without changing execution order.
        #[arg(short = 'r')]
        reverse: bool,
        /// Bypass `batch_max` and process/show all commands at the selected verbosity.
        #[arg(short = 'a')]
        all: bool,
    },
    /// Generate implementation responses or review implementation.
    #[command(args_conflicts_with_subcommands = true, subcommand_negates_reqs = true)]
    Code {
        /// WIP YAML path; input paths resolve beside this file.
        #[arg(required = true)]
        path: Option<String>,
        #[command(subcommand)]
        command: Option<CodeCommand>,
    },
    /// Generate shell completions; defaults to Zsh.
    Completions {
        #[arg(value_enum, default_value = "zsh")]
        shell: CompletionShell,
    },
    /// Start development services and CLI watching in the background.
    Dev,
    /// Flag inconsistencies between references and specifications.
    Flag {
        /// WIP YAML path; input paths resolve beside this file.
        path: String,
    },
    /// Format the CLI Rust source with cargo fmt.
    Format,
    /// Run the project's scripts/front.sh.
    Front,
    /// Generate refactor responses from a WIP YAML file.
    Refactor {
        /// WIP YAML path; input paths resolve beside this file.
        path: String,
    },
    /// Generate review responses from a WIP YAML file.
    Review {
        /// WIP YAML path; input paths resolve beside this file.
        #[arg(value_name = "PATH")]
        specification: String,
    },
    /// Run CLI tests; defaults to both Rust and Python.
    Test {
        #[arg(value_enum, default_value = "all")]
        suite: TestSuite,
    },
    /// Generate todo improvement proposals from a YAML specification.
    Todo {
        /// YAML specification; relative file references resolve beside this file.
        spec_file: String,
    },
    /// Run the project's scripts/up.sh.
    Up,
    /// Inspect work-in-progress files.
    Wip {
        #[command(subcommand)]
        command: WipCommand,
    },
}

#[derive(Subcommand)]
enum WipCommand {
    /// Show WIP actions, with highest-priority actions last.
    Status {
        /// Include OK actions and unchanged inputs.
        #[arg(short = 'v', long)]
        verbose: bool,
    },
}

#[derive(Subcommand)]
enum CodeCommand {
    /// Review implementation from a WIP YAML file.
    Review {
        /// WIP YAML path; input paths resolve beside this file.
        path: String,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
enum TestSuite {
    All,
    Python,
    Rust,
}

impl TestSuite {
    fn as_str(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Python => "python",
            Self::Rust => "rust",
        }
    }

    fn suites(self) -> &'static [Self] {
        match self {
            Self::All => &[Self::Rust, Self::Python],
            Self::Python => &[Self::Python],
            Self::Rust => &[Self::Rust],
        }
    }
}

#[derive(Clone, Copy, ValueEnum)]
enum CompletionShell {
    Bash,
    Zsh,
    Fish,
}

fn get_invocation(cli: &Cli, command_name: &str) -> String {
    match &cli.command {
        Commands::Batch {
            dry_run,
            verbose,
            reverse,
            all,
        } => {
            let mut invocation = "g batch".to_owned();

            if *dry_run {
                invocation.push_str(" --dry-run");
            }

            if *verbose > 0 {
                invocation.push_str(&format!(" -{}", "v".repeat(usize::from(*verbose))));
            }

            if *reverse {
                invocation.push_str(" -r");
            }

            if *all {
                invocation.push_str(" -a");
            }

            invocation
        }
        Commands::Test { suite } => format!("g test {}", suite.as_str()),
        Commands::Wip {
            command: WipCommand::Status { verbose },
        } => {
            if *verbose {
                "g wip status --verbose".to_owned()
            } else {
                "g wip status".to_owned()
            }
        }
        _ => format!("g {command_name}"),
    }
}

fn report_command_failure(message: &str, log_name: &str) {
    if logging::forward_command_output_to(
        io::Cursor::new(format!("{message}\n")),
        log_name,
    )
    .is_err()
    {
        logging::record(message);
        eprintln!("{}", logging::CommandLog::timestamped_message(message));
    }
}

fn main() -> ExitCode {
    if let Err(error) = logging::reset_command_logs(&["cli.log"]) {
        let message = format!("Failed to initialize CLI logs: {error}");
        logging::record(&message);
        eprintln!("{}", logging::CommandLog::timestamped_message(&message));
        return ExitCode::FAILURE;
    }

    let cli = Cli::try_parse().unwrap_or_else(|error| {
        logging::record(&error.to_string());
        error.exit()
    });

    let command_name = match &cli.command {
        Commands::Batch { .. } => "batch",
        Commands::Up => "up",
        Commands::Code {
            command: Some(CodeCommand::Review { .. }),
            ..
        } => "code review",
        Commands::Code { .. } => "code",
        Commands::Front => "front",
        Commands::Flag { .. } => "flag",
        Commands::Format => "format",
        Commands::Test { .. } => "test",
        Commands::Refactor { .. } => "refactor",
        Commands::Review { .. } => "review",
        Commands::Dev => "dev",
        Commands::Todo { .. } => "todo",
        Commands::Completions { .. } => "completions",
        Commands::Wip { .. } => "wip status",
    };

    let output_logs: &[&str] = match &cli.command {
        Commands::Front => &["front.log"],
        Commands::Up
        | Commands::Format
        | Commands::Test { .. }
        | Commands::Todo { .. }
        | Commands::Dev
        | Commands::Completions { .. } => &["terminal.log"],
        _ => &[],
    };

    if !output_logs.is_empty() {
        if let Err(error) = logging::reset_command_logs(output_logs) {
            let message = format!("Failed to initialize command output logs: {error}");
            logging::record(&message);
            eprintln!("{}", logging::CommandLog::timestamped_message(&message));
            return ExitCode::FAILURE;
        }
    }

    let invocation = get_invocation(&cli, command_name);

    logging::record(&format!("Started {invocation}"));

    let result = match cli.command {
        Commands::Batch {
            dry_run,
            verbose,
            reverse,
            all,
        } => commands::batch::run(dry_run, verbose, reverse, all),
        Commands::Completions { shell } => run_completions(shell),
        Commands::Dev => run_dev(),
        Commands::Flag { path } => commands::flag::run(&path),
        Commands::Todo { spec_file } => run_todo(&spec_file),
        Commands::Refactor { path } => commands::refactor::run(&path),
        Commands::Review { specification } => run_review(&specification),
        Commands::Up => run_script("bash", "scripts/up.sh", &[]),
        Commands::Front => run_script("bash", "scripts/front.sh", &[]),
        Commands::Code { path, command } => match (path, command) {
            (None, Some(CodeCommand::Review { path })) => commands::code_review::run(&path),
            (Some(path), None) => commands::code::run(&path),
            _ => unreachable!("clap requires either a path or a code subcommand"),
        },
        Commands::Format => run_format(),
        Commands::Test { suite } => run_tests(suite),
        Commands::Wip {
            command: WipCommand::Status { verbose },
        } => commands::status::run(verbose),
    };

    logging::record(&format!(
        "Finished {invocation}: {}",
        if result == ExitCode::SUCCESS {
            "success"
        } else {
            "failure"
        }
    ));

    result
}

fn run_review(specification: &str) -> ExitCode {
    commands::review::run(specification)
}

fn run_todo(spec_file: &str) -> ExitCode {
    match commands::todo::todo(spec_file) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            report_command_failure(&format!("Todo failed: {error}"), "terminal.log");
            ExitCode::FAILURE
        }
    }
}

fn run_completions(shell: CompletionShell) -> ExitCode {
    use std::io::Write;

    let shell = match shell {
        CompletionShell::Bash => Shell::Bash,
        CompletionShell::Zsh => Shell::Zsh,
        CompletionShell::Fish => Shell::Fish,
    };

    let mut output = Vec::new();
    generate(shell, &mut Cli::command(), "g", &mut output);

    let result = (|| -> Result<(), Box<dyn std::error::Error>> {
        let mut log = logging::open_command_log_file("completions")?;
        log.write_all(&output)?;
        log.flush()?;

        let stdout = io::stdout();
        let mut terminal = stdout.lock();
        terminal.write_all(&output)?;
        terminal.flush()?;

        Ok(())
    })();

    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            report_command_failure(
                &format!("Failed to write or log shell completions: {error}"),
                "terminal.log",
            );
            ExitCode::FAILURE
        }
    }
}

fn run_script(shell: &str, relative_path: &str, args: &[&str]) -> ExitCode {
    run_project_command(shell, &[], relative_path, args)
}

fn format_command(cli_dir: &std::path::Path) -> Command {
    let mut command = Command::new("cargo");
    command
        .arg("fmt")
        .arg("--manifest-path")
        .arg(cli_dir.join("Cargo.toml"))
        .current_dir(cli_dir);
    command
}

fn run_format() -> ExitCode {
    let Some(home) = env::var_os("HOME") else {
        report_command_failure("Cannot format CLI: HOME is not set", "terminal.log");
        return ExitCode::FAILURE;
    };

    let cli_dir = PathBuf::from(home).join("github.com/loicbourgois/gravitle/cli");

    match run_logged_command(&mut format_command(&cli_dir)) {
        Ok(status) => {
            logging::record(&format!("cargo fmt exited with {status}"));
            exit_code_from_status(status)
        }
        Err(error) => {
            report_command_failure(
                &format!("Failed to run or log cargo fmt: {error}"),
                "terminal.log",
            );
            ExitCode::FAILURE
        }
    }
}

fn run_project_command(
    program: &str,
    prefix_args: &[&str],
    relative_path: &str,
    args: &[&str],
) -> ExitCode {
    let log_name = if relative_path == "scripts/front.sh" {
        "front.log"
    } else {
        "terminal.log"
    };

    let Some(home) = env::var_os("HOME") else {
        report_command_failure("HOME is not set", log_name);
        return ExitCode::FAILURE;
    };
    let project_dir = PathBuf::from(home).join("github.com/loicbourgois/gravitle");
    let path = project_dir.join(relative_path);

    let mut command = project_command(&project_dir, program, prefix_args, relative_path, args);

    match run_logged_command_to(&mut command, log_name) {
        Ok(status) => {
            logging::record(&format!(
                "{program} for {} exited with {status}",
                logging::display_path(&path)
            ));
            exit_code_from_status(status)
        }
        Err(error) => {
            report_command_failure(
                &format!(
                    "Failed to run or log {program} for {}: {error}",
                    logging::display_path(&path)
                ),
                log_name,
            );
            ExitCode::FAILURE
        }
    }
}

fn test_commands(cli_dir: &std::path::Path, suite: TestSuite) -> Vec<Command> {
    suite
        .suites()
        .iter()
        .map(|suite| {
            let mut command = match suite {
                TestSuite::Rust => {
                    let mut command = Command::new("cargo");
                    command
                        .arg("test")
                        .arg("--manifest-path")
                        .arg(cli_dir.join("Cargo.toml"));
                    command
                }
                TestSuite::Python => {
                    let mut command = Command::new("uv");
                    command
                        .args([
                            "run",
                            "--no-project",
                            "python",
                            "-u",
                            "-m",
                            "unittest",
                            "discover",
                            "-s",
                        ])
                        .arg(cli_dir.join("scripts"))
                        .args(["-p", "*_test.py"]);
                    command
                }
                TestSuite::All => unreachable!("all expands into individual suites"),
            };
            command.current_dir(cli_dir);
            command
        })
        .collect()
}

fn run_tests(suite: TestSuite) -> ExitCode {
    let Some(home) = env::var_os("HOME") else {
        report_command_failure("Cannot run tests: HOME is not set", "terminal.log");
        return ExitCode::FAILURE;
    };

    let cli_dir = PathBuf::from(home).join("github.com/loicbourgois/gravitle/cli");
    let mut succeeded = true;

    for mut command in test_commands(&cli_dir, suite) {
        let program = command.get_program().to_string_lossy().into_owned();

        match run_logged_command(&mut command) {
            Ok(status) => {
                logging::record(&format!("{program} tests exited with {status}"));
                if !status.success() {
                    succeeded = false;
                }
            }
            Err(error) => {
                report_command_failure(
                    &format!("Failed to run or log {program} tests: {error}"),
                    "terminal.log",
                );
                succeeded = false;
            }
        }
    }

    if succeeded {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

fn run_logged_command(command: &mut Command) -> io::Result<ExitStatus> {
    run_logged_command_to(command, "terminal.log")
}

fn project_command(
    project_dir: &std::path::Path,
    program: &str,
    prefix_args: &[&str],
    relative_path: &str,
    args: &[&str],
) -> Command {
    let mut command = Command::new(program);
    command
        .args(prefix_args)
        .arg(project_dir.join(relative_path))
        .args(args)
        .current_dir(project_dir);
    command
}

fn run_logged_command_to(command: &mut Command, log_name: &str) -> io::Result<ExitStatus> {
    let mut child = command
        .env(logging::OUTPUT_DELEGATED_ENV, "1")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;

    let stdout = child.stdout.take().expect("stdout was piped");
    let stderr = child.stderr.take().expect("stderr was piped");

    thread::scope(|scope| {
        let stdout_worker =
            scope.spawn(|| logging::forward_command_output_to(BufReader::new(stdout), log_name));
        let stderr_worker =
            scope.spawn(|| logging::forward_command_output_to(BufReader::new(stderr), log_name));

        let status = child.wait();

        let stdout_result = stdout_worker
            .join()
            .unwrap_or_else(|_| Err(io::Error::other("stdout reader panicked")));
        let stderr_result = stderr_worker
            .join()
            .unwrap_or_else(|_| Err(io::Error::other("stderr reader panicked")));

        let status = status?;
        stdout_result?;
        stderr_result?;
        Ok(status)
    })
}

fn run_dev() -> ExitCode {
    let Some(home) = env::var_os("HOME") else {
        report_command_failure(
            "Cannot run development services: HOME is not set",
            "terminal.log",
        );
        return ExitCode::FAILURE;
    };

    let project_dir = PathBuf::from(home).join("github.com/loicbourgois/gravitle");

    let mut command = Command::new("uv");
    command
        .args(["run", "--no-project", "--with", "pyyaml", "python", "-u"])
        .arg(project_dir.join("cli/scripts/dev.py"))
        .current_dir(&project_dir)
        .stdin(Stdio::null())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit());

    // Wait for initialization, not for the detached log worker's output.
    match command.status() {
        Ok(status) => exit_code_from_status(status),
        Err(error) => {
            report_command_failure(
                &format!("Failed to run development services: {error}"),
                "terminal.log",
            );
            ExitCode::FAILURE
        }
    }
}

fn exit_code_from_status(status: ExitStatus) -> ExitCode {
    ExitCode::from(status.code().unwrap_or(1).clamp(0, 255) as u8)
}
