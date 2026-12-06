use crate::cli::OutputFormat;
use crate::models::AuditReport;
use anyhow::Result;
use std::fmt::Write as FmtWrite;

pub fn render(report: &AuditReport, format: OutputFormat) -> Result<String> {
    match format {
        OutputFormat::Md => Ok(render_markdown(report)),
        OutputFormat::Json => Ok(serde_json::to_string_pretty(report)?),
    }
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
    let _ = writeln!(
        out,
        "- **Execution Time:** `{:.2} ms` (Walk: `{:.2} ms` | Analyze: `{:.2} ms`)",
        report.timings.total_ms, report.timings.walk_ms, report.timings.analyze_ms
    );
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
