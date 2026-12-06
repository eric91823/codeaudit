use clap::{Parser, ValueEnum};
use std::path::PathBuf;

#[derive(Parser, Debug)]
#[command(
    name = "codeaudit",
    version,
    about = "Recursively audit source files exceeding a line threshold and generate a report."
)]
pub struct Cli {
    /// Base directory to recursively walk
    #[arg(default_value = ".")]
    pub base_dir: PathBuf,

    /// Language presets to target (e.g., py, python, ts, js). Comma-separated or repeatable.
    #[arg(short = 'l', long, value_delimiter = ',')]
    pub lang: Vec<String>,

    /// Explicit file extensions to target without dots (e.g., py,pyi,ts,tsx).
    #[arg(short = 'e', long, value_delimiter = ',')]
    pub extensions: Vec<String>,

    /// Directory names or glob patterns to exclude. Comma-separated or repeatable.
    #[arg(short = 'x', long, value_delimiter = ',')]
    pub exclude: Vec<String>,

    /// Line count threshold. Files with MORE than this many lines are deeply analyzed and reported.
    #[arg(short = 'm', long, default_value_t = 300)]
    pub max_lines: usize,

    /// Output file path for the generated report
    #[arg(short = 'o', long, default_value = "audit_report.md")]
    pub output: PathBuf,

    /// Report output format
    #[arg(short = 'f', long, value_enum, default_value_t = OutputFormat::Md)]
    pub format: OutputFormat,

    /// Metric to sort flagged files by (descending)
    #[arg(long, value_enum, default_value_t = SortBy::Lines)]
    pub sort_by: SortBy,

    /// Exclude test directories and test files (tests/, __tests__/, test_*, *_test.*, *.test.*, *.spec.*)
    #[arg(long, default_value_t = false)]
    pub no_tests: bool,

    /// Disable built-in default excludes (node_modules, .venv, __pycache__, etc.)
    #[arg(long, default_value_t = false)]
    pub no_default_excludes: bool,

    /// Ignore .gitignore rules while walking
    #[arg(long, default_value_t = false)]
    pub no_gitignore: bool,
}

#[derive(Copy, Clone, Debug, ValueEnum)]
pub enum OutputFormat {
    Md,
    Json,
}

#[derive(Copy, Clone, Debug, ValueEnum)]
pub enum SortBy {
    Lines,
    Code,
    Functions,
    Todos,
}
