# Reasoning

The supplied implementation lacks `g watch`, reads credentials from YAML instead of the required raw-text file, and omits existing commands from its documentation.

Full conformance remains blocked by missing `commands::todo` and `commands::review` implementations, file://./../../../gravitle/cli/scripts/dev.py, and file://./../../../gravitle/cli/README.md. Tests were not run or added.

# Executive summary

- Add `g watch start|status|stop`, including generated completions and logged script execution.
- Read the OpenRouter key from the specified raw-text file.
- Ignore all nonempty generated response suffixes.
- Document every exposed command.

# Updates

## file://./../../../gravitle/cli/src/main.rs

### Expose watcher management and correct review help

Replace the complete command enum:

```rust
#[derive(Subcommand)]
enum Commands {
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
    /// Format the CLI Rust source with cargo fmt.
    Format,
    /// Run the project's scripts/front.sh.
    Front,
    /// Review files from a YAML specification.
    Review {
        /// YAML path or unique filename prefix in the Moonlighter review directory.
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
    /// Manage background CLI rebuilding and installation.
    Watch {
        #[arg(value_parser = ["start", "status", "stop"], default_value = "start")]
        action: String,
    },
}
```

Replace the complete entry point:

```rust
fn main() -> ExitCode {
    let cli = Cli::parse();

    let command_name = match &cli.command {
        Commands::Up => "up",
        Commands::Code {
            command: Some(CodeCommand::Review { .. }),
            ..
        } => "code review",
        Commands::Code { .. } => "code",
        Commands::Front => "front",
        Commands::Format => "format",
        Commands::Test { .. } => "test",
        Commands::Review { .. } => "review",
        Commands::Dev => "dev",
        Commands::Todo { .. } => "todo",
        Commands::Completions { .. } => "completions",
        Commands::Watch { .. } => "watch",
    };
    let invocation = match &cli.command {
        Commands::Test { suite } => format!("g test {}", suite.as_str()),
        Commands::Watch { action } => format!("g watch {action}"),
        _ => format!("g {command_name}"),
    };

    logging::record(&format!("Started {invocation}"));

    let result = match cli.command {
        Commands::Completions { shell } => {
            let shell = match shell {
                CompletionShell::Bash => Shell::Bash,
                CompletionShell::Zsh => Shell::Zsh,
                CompletionShell::Fish => Shell::Fish,
            };
            generate(shell, &mut Cli::command(), "g", &mut std::io::stdout());
            ExitCode::SUCCESS
        }
        Commands::Dev => run_dev(),
        Commands::Todo { spec_file } => run_todo(&spec_file),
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
        Commands::Watch { action } => {
            run_script("zsh", "cli/scripts/watch.sh", &[action.as_str()])
        }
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
```

## file://./../../../gravitle/cli/src/openrouter/mod.rs

### Read the specified raw-text credential file

Replace both credential-loading functions. No YAML parsing or fallback remains.

```rust
pub fn openrouter_api_key() -> Result<String, Box<dyn std::error::Error>> {
    let home = std::env::var_os("HOME").ok_or("HOME is not set")?;
    let path = std::path::PathBuf::from(home)
        .join("github.com/loicbourgois/gravitle_local/openrouter_key");

    read_api_key(&path)
}

fn read_api_key(path: &std::path::Path) -> Result<String, Box<dyn std::error::Error>> {
    let contents = std::fs::read_to_string(path).map_err(|error| {
        format!(
            "Could not read OpenRouter API key file {}: {error}",
            path.display()
        )
    })?;
    let key = contents.trim();

    if key.is_empty() {
        return Err(format!(
            "OpenRouter API key file {} is empty",
            path.display()
        )
        .into());
    }

    Ok(key.to_owned())
}
```

## file://./../../../gravitle/cli/scripts/watch.py

### Exclude generated responses without restricting model-name characters

```python
def is_generated_todo_output(name):
    return (
        name.endswith(".t.p.md")
        or re.search(r"\.t\.r\.[^/]+\.md\Z", name) is not None
    )
```

## file://./../../../gravitle/cli/documentation/commands.yml

### Include all exposed commands and watcher actions

Replace the file contents:

```yaml
g:
  code:
    _description: Generate implementation responses from a WIP YAML path.
    review: Review implementation from a WIP YAML path.
  completions:
    _description: Generate shell completions; defaults to zsh.
    shells:
      bash: Generate Bash completions.
      zsh: Generate Zsh completions.
      fish: Generate Fish completions.
  dev: Start development services and CLI watching in the background.
  format: Format CLI Rust source with cargo fmt from any directory.
  front: Run ~/github.com/loicbourgois/gravitle/scripts/front.sh and forward output to the terminal and cli/logs/front.log.
  review:
    _description: Review files using models, files, and rules from a YAML specification.
    specification: Required YAML path or unique filename prefix in ~/github.com/loicbourgois/gravitle/front/moonlighter/review; for example, g review 01.
    outputs: Save the prompt and successful responses beside the specification using .t.p.md and .t.r.<short model name>.md suffixes.
  test:
    _description: Run CLI tests from any directory; defaults to all. Stream timestamped output to the terminal and cli/logs/terminal.log, retaining the latest 100 lines.
    all: Run both Rust and Python tests; fail if either suite fails.
    python: Discover *_test.py in cli/scripts using Python unittest through uv.
    rust: Run cargo test using cli/Cargo.toml.
  todo:
    _description: Generate improvement proposals using models, files, and rules from a required YAML specification.
    inputs: Resolve relative file references beside the specification and report missing files before API requests.
    credentials: Read the raw-text key from ~/github.com/loicbourgois/gravitle_local/openrouter_key.
    outputs: Save the prompt and successful responses beside the specification using .t.p.md and .t.r.<short model name>.md suffixes.
    success: Succeed when at least one model response is saved.
  up: Run ~/github.com/loicbourgois/gravitle/scripts/up.sh.
  watch:
    _description: Manage background CLI rebuilding through ~/github.com/loicbourgois/gravitle/cli/scripts/watch.sh; defaults to start.
    start: Start background rebuilding and installation, including shell completions.
    status: Report whether the watcher is active.
    stop: Stop the watcher and running build helpers.
```

# Status

MISSING CONTEXT