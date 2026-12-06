use crate::cli::Cli;
use anyhow::{Context, Result};
use ignore::WalkBuilder;
use ignore::overrides::OverrideBuilder;
use std::collections::HashSet;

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

const TEST_EXCLUDE_DIRS: &[&str] = &["tests", "test", "__tests__"];
const TEST_EXCLUDE_FILES: &[&str] = &["test_*.*", "*_test.*", "*.test.*", "*.spec.*"];

pub fn resolve_target_extensions(langs: &[String], custom_exts: &[String]) -> HashSet<String> {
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

pub fn build_walker(cli: &Cli) -> Result<ignore::Walk> {
    let mut override_builder = OverrideBuilder::new(&cli.base_dir);

    if !cli.no_default_excludes {
        for pat in DEFAULT_EXCLUDES {
            override_builder.add(&format!("!{pat}"))?;
            override_builder.add(&format!("!**/{pat}/**"))?;
        }
    }

    if cli.no_tests {
        for dir in TEST_EXCLUDE_DIRS {
            override_builder.add(&format!("!{dir}"))?;
            override_builder.add(&format!("!**/{dir}/**"))?;
        }
        for file_pat in TEST_EXCLUDE_FILES {
            override_builder.add(&format!("!{file_pat}"))?;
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
