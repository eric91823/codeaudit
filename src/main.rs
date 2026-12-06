use anyhow::{Context, Result};
use chrono::Local;
use clap::{Parser, ValueEnum};
use ignore::WalkBuilder;
use ignore::overrides::OverrideBuilder;
use rayon::prelude::*;
use regex::Regex;
use serde::Serialize;
use std::collections::HashSet;
use std::fmt::Write as FmtWrite;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

const DEFAULT_EXCLUDES: &[&str] = &[
    ".git",
    "__pycache__",
    ".venv",
    "venv",
    "env",
    ".mypy_cache",
    ".pytest_cache",
    ".ruff_cache",
    "node_modules",
    "dist",
    "build",
    ".next",
    "target",
    "coverage",
];

#[derive(Parser, Debug)]
#[command(
    name = "codeaudit",
    version,
    about = "Recursively audit source files exceeding a line threshold and generate a report."
)]
struct Cli {
    /// Base directory to recursively walk
    #[arg(default_value = ".")]
    base_dir: PathBuf,

    /// Language presets to target (e.g., py, python, ts, js). Comma-separated or repeatable.
    #[arg(short = 'l', long, value_delimiter = ',')]
    lang: Vec<String>,

    /// Explicit file extensions to target without dots (e.g., py,pyi,ts,tsx).
    #[arg(short = 'e', long, value_delimiter = ',')]
    extensions: Vec<String>,

    /// Directory names or glob patterns to exclude. Comma-separated or repeatable.
    #[arg(short = 'x', long, value_delimiter = ',')]
    exclude: Vec<String>,

    /// Line count threshold. Files with MORE than this many lines are deeply analyzed and reported.
    #[arg(short = 'm', long, default_value_t = 300)]
    max_lines: usize,

    /// Output file path for the generated report
    #[arg(short = 'o', long, default_value = "audit_report.md")]
    output: PathBuf,

    /// Report output format
    #[arg(short = 'f', long, value_enum, default_value_t = OutputFormat::Md)]
    format: OutputFormat,

    /// Metric to sort flagged files by (descending)
    #[arg(long, value_enum, default_value_t = SortBy::Lines)]
    sort_by: SortBy,

    /// Disable built-in default excludes (node_modules, .venv, __pycache__, etc.)
    #[arg(long, default_value_t = false)]
    no_default_excludes: bool,

    /// Ignore .gitignore rules while walking
    #[arg(long, default_value_t = false)]
    no_gitignore: bool,
}

#[derive(Copy, Clone, Debug, ValueEnum)]
enum OutputFormat {
    Md,
    Json,
}

#[derive(Copy, Clone, Debug, ValueEnum)]
enum SortBy {
    Lines,
    Code,
    Functions,
    Todos,
}

#[derive(Copy, Clone, Debug, Serialize)]
#[serde(rename_all = "lowercase")]
enum FileFlavor {
    Python,
    JsTs,
    Generic,
}

#[derive(Debug, Serialize)]
struct FileMetrics {
    path: String,
    extension: String,
    flavor: FileFlavor,
    size_kb: f64,
    total_lines: usize,
    code_lines: usize,
    comment_lines: usize,
    blank_lines: usize,
    functions: usize,
    classes_or_types: usize,
    imports: usize,
    todos: usize,
    max_line_length: usize,
}

#[derive(Debug, Serialize)]
struct AuditReport {
    generated_at: String,
    base_dir: String,
    max_lines_threshold: usize,
    targeted_extensions: Vec<String>,
    total_matching_files_scanned: usize,
    files_flagged: usize,
    files_skipped_unreadable: usize,
    flagged_files: Vec<FileMetrics>,
}

enum ScanOutcome {
    Flagged(FileMetrics),
    BelowThreshold,
    Unreadable,
}

struct CompiledPatterns {
    py_fn: Regex,
    py_class: Regex,
    py_import: Regex,
    js_fn: Regex,
    js_class_type: Regex,
    js_import: Regex,
    todo: Regex,
}

fn patterns() -> &'static CompiledPatterns {
    static PATTERNS: OnceLock<CompiledPatterns> = OnceLock::new();
    PATTERNS.get_or_init(|| CompiledPatterns {
        py_fn: Regex::new(r"^\s*(?:async\s+)?def\s+[A-Za-z_][A-Za-z0-9_]*\s*\(").unwrap(),
        py_class: Regex::new(r"^\s*class\s+[A-Za-z_][A-Za-z0-9_]*").unwrap(),
        py_import: Regex::new(r"^\s*(?:import\s+|from\s+\S+\s+import\s+)").unwrap(),
        js_fn: Regex::new(
            r"^\s*(?:export\s+)?(?:default\s+)?(?:async\s+)?function\s+[A-Za-z_$][\w$]*\s*\(|^\s*(?:export\s+)?(?:const|let|var)\s+[A-Za-z_$][\w$]*\s*=\s*(?:async\s*)?(?:\([^)]*\)|[A-Za-z_$][\w$]*)\s*=>",
        )
        .unwrap(),
        js_class_type: Regex::new(
            r"^\s*(?:export\s+)?(?:default\s+)?(?:abstract\s+)?(?:class|interface|type)\s+[A-Za-z_$][\w$]*",
        )
        .unwrap(),
        js_import: Regex::new(r"^\s*import\s+|require\s*\(").unwrap(),
        todo: Regex::new(r"(?i)\b(?:TODO|FIXME|HACK|XXX)\b").unwrap(),
    })
}

fn resolve_target_extensions(langs: &[String], custom_exts: &[String]) -> HashSet<String> {
    let mut exts = HashSet::new();

    for lang in langs {
        match lang.trim().to_ascii_lowercase().as_str() {
            "py" | "python" => {
                exts.insert("py".to_string());
                exts.insert("pyi".to_string());
            }
            "ts" | "typescript" => {
                exts.insert("ts".to_string());
                exts.insert("tsx".to_string());
                exts.insert("mts".to_string());
                exts.insert("cts".to_string());
            }
            "js" | "javascript" => {
                exts.insert("js".to_string());
                exts.insert("jsx".to_string());
                exts.insert("mjs".to_string());
                exts.insert("cjs".to_string());
            }
            "ts/js" | "js/ts" | "web" => {
                for e in ["ts", "tsx", "mts", "cts", "js", "jsx", "mjs", "cjs"] {
                    exts.insert(e.to_string());
                }
            }
            other if !other.is_empty() => {
                exts.insert(other.trim_start_matches('.').to_string());
            }
            _ => {}
        }
    }

    for ext in custom_exts {
        let cleaned = ext.trim().trim_start_matches('.').to_ascii_lowercase();
        if !cleaned.is_empty() {
            exts.insert(cleaned);
        }
    }

    // Default to Python if neither --lang nor --extensions was supplied
    if exts.is_empty() {
        exts.insert("py".to_string());
    }

    exts
}

fn detect_flavor(ext: &str) -> FileFlavor {
    match ext {
        "py" | "pyi" => FileFlavor::Python,
        "ts" | "tsx" | "mts" | "cts" | "js" | "jsx" | "mjs" | "cjs" => FileFlavor::JsTs,
        _ => FileFlavor::Generic,
    }
}

fn build_walker(cli: &Cli) -> Result<ignore::Walk> {
    let mut override_builder = OverrideBuilder::new(&cli.base_dir);

    if !cli.no_default_excludes {
        for pat in DEFAULT_EXCLUDES {
            override_builder.add(&format!("!{pat}"))?;
            override_builder.add(&format!("!**/{pat}/**"))?;
        }
    }

    for raw_pat in &cli.exclude {
        let pat = raw_pat.trim().trim_start_matches('!');
        if pat.is_empty() {
            continue;
        }
        override_builder.add(&format!("!{pat}"))?;
        if !pat.contains('/') && !pat.contains('*') {
            override_builder.add(&format!("!**/{pat}/**"))?;
        }
    }

    let overrides = override_builder
        .build()
        .context("Failed to compile exclude glob patterns")?;

    let mut builder = WalkBuilder::new(&cli.base_dir);
    builder
        .hidden(false)
        .git_ignore(!cli.no_gitignore)
        .git_global(!cli.no_gitignore)
        .git_exclude(!cli.no_gitignore)
        .overrides(overrides);

    Ok(builder.build())
}

fn inspect_file(path: &Path, base_dir: &Path, max_lines: usize) -> ScanOutcome {
    let content = match fs::read_to_string(path) {
        Ok(c) => c,
        Err(_) => return ScanOutcome::Unreadable,
    };

    // Fast path: check total line count before running deeper analysis
    let total_lines = content.lines().count();
    if total_lines <= max_lines {
        return ScanOutcome::BelowThreshold;
    }

    let size_kb = fs::metadata(path)
        .map(|m| (m.len() as f64) / 1024.0)
        .unwrap_or(0.0);

    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let flavor = detect_flavor(&ext);
    let pats = patterns();

    let mut blank_lines = 0usize;
    let mut comment_lines = 0usize;
    let mut code_lines = 0usize;
    let mut functions = 0usize;
    let mut classes_or_types = 0usize;
    let mut imports = 0usize;
    let mut todos = 0usize;
    let mut max_line_length = 0usize;

    // Track multi-line comment / docstring state
    let mut in_py_docstring: Option<&str> = None;
    let mut in_js_block_comment = false;

    for line in content.lines() {
        let len = line.chars().count();
        if len > max_line_length {
            max_line_length = len;
        }

        if pats.todo.is_match(line) {
            todos += 1;
        }

        let trimmed = line.trim();
        if trimmed.is_empty() {
            blank_lines += 1;
            continue;
        }

        match flavor {
            FileFlavor::Python => {
                if let Some(delim) = in_py_docstring {
                    comment_lines += 1;
                    if trimmed.contains(delim) {
                        in_py_docstring = None;
                    }
                    continue;
                }

                if trimmed.starts_with('#') {
                    comment_lines += 1;
                    continue;
                }

                if trimmed.starts_with("\"\"\"") || trimmed.starts_with("'''") {
                    let delim = if trimmed.starts_with("\"\"\"") {
                        "\"\"\""
                    } else {
                        "'''"
                    };
                    comment_lines += 1;
                    // Single-line docstring if delimiter appears twice
                    let rest = &trimmed[3..];
                    if !rest.contains(delim) {
                        in_py_docstring = Some(delim);
                    }
                    continue;
                }

                code_lines += 1;
                if pats.py_fn.is_match(line) {
                    functions += 1;
                }
                if pats.py_class.is_match(line) {
                    classes_or_types += 1;
                }
                if pats.py_import.is_match(line) {
                    imports += 1;
                }
            }
            FileFlavor::JsTs => {
                if in_js_block_comment {
                    comment_lines += 1;
                    if trimmed.contains("*/") {
                        in_js_block_comment = false;
                    }
                    continue;
                }

                if trimmed.starts_with("//") {
                    comment_lines += 1;
                    continue;
                }

                if trimmed.starts_with("/*") {
                    comment_lines += 1;
                    if !trimmed.contains("*/") {
                        in_js_block_comment = true;
                    }
                    continue;
                }

                code_lines += 1;
                if pats.js_fn.is_match(line) {
                    functions += 1;
                }
                if pats.js_class_type.is_match(line) {
                    classes_or_types += 1;
                }
                if pats.js_import.is_match(line) {
                    imports += 1;
                }
            }
            FileFlavor::Generic => {
                if trimmed.starts_with('#') || trimmed.starts_with("//") {
                    comment_lines += 1;
                } else {
                    code_lines += 1;
                }
            }
        }
    }

    let rel_path = path
        .strip_prefix(base_dir)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/");

    ScanOutcome::Flagged(FileMetrics {
        path: rel_path,
        extension: ext,
        flavor,
        size_kb: (size_kb * 100.0).round() / 100.0,
        total_lines,
        code_lines,
        comment_lines,
        blank_lines,
        functions,
        classes_or_types,
        imports,
        todos,
        max_line_length,
    })
}

fn render_markdown(report: &AuditReport) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "# Directory Walk & Code Audit Report\n");
    let _ = writeln!(out, "- **Generated:** {}", report.generated_at);
    let _ = writeln!(out, "- **Base Directory:** `{}`", report.base_dir);
    let _ = writeln!(
        out,
        "- **Targeted Extensions:** `{}`",
        report.targeted_extensions.join(", ")
    );
    let _ = writeln!(
        out,
        "- **Threshold:** `> {}` total lines",
        report.max_lines_threshold
    );
    let _ = writeln!(
        out,
        "- **Files Scanned:** {}",
        report.total_matching_files_scanned
    );
    let _ = writeln!(
        out,
        "- **Files Flagged (> threshold):** {}",
        report.files_flagged
    );
    if report.files_skipped_unreadable > 0 {
        let _ = writeln!(
            out,
            "- **Skipped (Non-UTF8 / Unreadable):** {}",
            report.files_skipped_unreadable
        );
    }
    let _ = writeln!(out);

    if report.flagged_files.is_empty() {
        let _ = writeln!(
            out,
            "No files exceeded the `{}` line threshold.",
            report.max_lines_threshold
        );
        return out;
    }

    let _ = writeln!(out, "## Flagged Files Breakdown\n");
    let _ = writeln!(
        out,
        "| File | Total | Code | Comments | Blank | Funcs | Classes/Types | Imports | TODOs | Size (KB) | Max Line |"
    );
    let _ = writeln!(
        out,
        "| :--- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |"
    );

    for f in &report.flagged_files {
        let _ = writeln!(
            out,
            "| `{}` | {} | {} | {} | {} | {} | {} | {} | {} | {:.2} | {} |",
            f.path,
            f.total_lines,
            f.code_lines,
            f.comment_lines,
            f.blank_lines,
            f.functions,
            f.classes_or_types,
            f.imports,
            f.todos,
            f.size_kb,
            f.max_line_length
        );
    }

    let _ = writeln!(out, "\n## Flagged File List (For Further Analysis)\n");
    for f in &report.flagged_files {
        let _ = writeln!(
            out,
            "- `{}` ({} lines, {} funcs)",
            f.path, f.total_lines, f.functions
        );
    }

    out
}

fn main() -> Result<()> {
    let cli = Cli::parse();

    if !cli.base_dir.exists() {
        anyhow::bail!("Base directory does not exist: {}", cli.base_dir.display());
    }

    let target_exts = resolve_target_extensions(&cli.lang, &cli.extensions);
    let walker = build_walker(&cli)?;

    let mut candidate_files: Vec<PathBuf> = Vec::new();
    for entry in walker.flatten() {
        if entry.file_type().is_some_and(|ft| ft.is_file()) {
            let path = entry.path();
            let matches_ext = path
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| target_exts.contains(&e.to_ascii_lowercase()))
                .unwrap_or(false);
            if matches_ext {
                candidate_files.push(path.to_path_buf());
            }
        }
    }

    let total_scanned = candidate_files.len();

    let outcomes: Vec<ScanOutcome> = candidate_files
        .par_iter()
        .map(|p| inspect_file(p, &cli.base_dir, cli.max_lines))
        .collect();

    let mut flagged_files = Vec::new();
    let mut skipped_unreadable = 0usize;

    for outcome in outcomes {
        match outcome {
            ScanOutcome::Flagged(metrics) => flagged_files.push(metrics),
            ScanOutcome::BelowThreshold => {}
            ScanOutcome::Unreadable => skipped_unreadable += 1,
        }
    }

    match cli.sort_by {
        SortBy::Lines => flagged_files.sort_by(|a, b| b.total_lines.cmp(&a.total_lines)),
        SortBy::Code => flagged_files.sort_by(|a, b| b.code_lines.cmp(&a.code_lines)),
        SortBy::Functions => flagged_files.sort_by(|a, b| b.functions.cmp(&a.functions)),
        SortBy::Todos => flagged_files.sort_by(|a, b| b.todos.cmp(&a.todos)),
    }

    let mut sorted_exts: Vec<String> = target_exts.into_iter().collect();
    sorted_exts.sort();

    let report = AuditReport {
        generated_at: Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
        base_dir: cli
            .base_dir
            .canonicalize()
            .unwrap_or_else(|_| cli.base_dir.clone())
            .to_string_lossy()
            .to_string(),
        max_lines_threshold: cli.max_lines,
        targeted_extensions: sorted_exts,
        total_matching_files_scanned: total_scanned,
        files_flagged: flagged_files.len(),
        files_skipped_unreadable: skipped_unreadable,
        flagged_files,
    };

    let output_content = match cli.format {
        OutputFormat::Md => render_markdown(&report),
        OutputFormat::Json => serde_json::to_string_pretty(&report)?,
    };

    fs::write(&cli.output, output_content)
        .with_context(|| format!("Failed to write report to {}", cli.output.display()))?;

    println!(
        "Scanned {} files | Flagged {} files (> {} lines) | Report saved to {}",
        report.total_matching_files_scanned,
        report.files_flagged,
        report.max_lines_threshold,
        cli.output.display()
    );

    Ok(())
}
