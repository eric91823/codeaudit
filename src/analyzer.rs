use crate::models::{FileFlavor, FileMetrics, ScanOutcome};
use regex::Regex;
use std::fs;
use std::path::Path;
use std::sync::OnceLock;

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

fn detect_flavor(ext: &str) -> FileFlavor {
    match ext {
        "py" | "pyi" => FileFlavor::Python,
        "ts" | "tsx" | "mts" | "cts" | "js" | "jsx" | "mjs" | "cjs" => FileFlavor::JsTs,
        _ => FileFlavor::Generic,
    }
}

pub fn inspect_file(path: &Path, base_dir: &Path, max_lines: usize) -> ScanOutcome {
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
