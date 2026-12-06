mod analyzer;
mod cli;
mod models;
mod report;
mod walker;

use analyzer::inspect_file;
use anyhow::{Context, Result};
use chrono::Local;
use clap::Parser;
use cli::{Cli, SortBy};
use models::{AuditReport, ExecutionTimings, ScanOutcome};
use rayon::prelude::*;
use std::fs;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use walker::{build_walker, resolve_target_extensions};

fn track_time<F, T>(operation: F) -> (T, Duration)
where
    F: FnOnce() -> T,
{
    let start = Instant::now();
    let result = operation();
    (result, start.elapsed())
}

fn to_ms(d: Duration) -> f64 {
    (d.as_secs_f64() * 1000.0 * 100.0).round() / 100.0
}

fn format_duration(d: Duration) -> String {
    let secs = d.as_secs_f64();
    if secs < 1.0 {
        format!("{:.2} ms", secs * 1000.0)
    } else {
        format!("{:.3} s", secs)
    }
}

fn main() -> Result<()> {
    let total_start = Instant::now();
    let cli = Cli::parse();

    if !cli.base_dir.exists() {
        anyhow::bail!("Base directory does not exist: {}", cli.base_dir.display());
    }

    let target_exts = resolve_target_extensions(&cli.lang, &cli.extensions);
    let walker = build_walker(&cli)?;

    // Phase 1: Directory walk & extension filter
    let (candidate_files, walk_dur) = track_time(|| {
        let mut files: Vec<PathBuf> = Vec::new();
        for entry in walker.flatten() {
            if entry.file_type().is_some_and(|ft| ft.is_file()) {
                let path = entry.path();
                let matches_ext = path
                    .extension()
                    .and_then(|e| e.to_str())
                    .map(|e| target_exts.contains(&e.to_ascii_lowercase()))
                    .unwrap_or(false);
                if matches_ext {
                    files.push(path.to_path_buf());
                }
            }
        }
        files
    });

    let total_scanned = candidate_files.len();

    // Phase 2: Parallel file inspection & sorting
    let ((flagged_files, skipped_unreadable), analyze_dur) = track_time(|| {
        let outcomes: Vec<ScanOutcome> = candidate_files
            .par_iter()
            .map(|p| inspect_file(p, &cli.base_dir, cli.max_lines))
            .collect();

        let mut flagged = Vec::new();
        let mut unreadable = 0usize;

        for outcome in outcomes {
            match outcome {
                ScanOutcome::Flagged(metrics) => flagged.push(metrics),
                ScanOutcome::BelowThreshold => {}
                ScanOutcome::Unreadable => unreadable += 1,
            }
        }

        match cli.sort_by {
            SortBy::Lines => flagged.sort_by(|a, b| b.total_lines.cmp(&a.total_lines)),
            SortBy::Code => flagged.sort_by(|a, b| b.code_lines.cmp(&a.code_lines)),
            SortBy::Functions => flagged.sort_by(|a, b| b.functions.cmp(&a.functions)),
            SortBy::Todos => flagged.sort_by(|a, b| b.todos.cmp(&a.todos)),
        }

        (flagged, unreadable)
    });

    let mut sorted_exts: Vec<String> = target_exts.into_iter().collect();
    sorted_exts.sort();

    let base_dir = cli
        .base_dir
        .canonicalize()
        .unwrap_or_else(|_| cli.base_dir.clone())
        .to_string_lossy()
        .trim_start_matches(r"\\?\")
        .to_string();

    let mut report = AuditReport {
        generated_at: Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
        base_dir,
        max_lines_threshold: cli.max_lines,
        targeted_extensions: sorted_exts,
        total_matching_files_scanned: total_scanned,
        files_flagged: flagged_files.len(),
        files_skipped_unreadable: skipped_unreadable,
        timings: ExecutionTimings {
            walk_ms: to_ms(walk_dur),
            analyze_ms: to_ms(analyze_dur),
            total_ms: 0.0,
        },
        flagged_files,
    };

    // Phase 3: Serialize & write report
    let (write_res, report_dur) = track_time(|| -> Result<()> {
        report.timings.total_ms = to_ms(total_start.elapsed());
        let output_content = report::render(&report, cli.format)?;
        fs::write(&cli.output, output_content)
            .with_context(|| format!("Failed to write report to {}", cli.output.display()))
    });
    write_res?;

    let total_dur = total_start.elapsed();

    println!(
        "Scanned {} files | Flagged {} files (> {} lines) | Saved to {}",
        report.total_matching_files_scanned,
        report.files_flagged,
        report.max_lines_threshold,
        cli.output.display()
    );
    println!(
        "[Timing] Total: {} (Walk: {} | Analyze: {} | Report: {})",
        format_duration(total_dur),
        format_duration(walk_dur),
        format_duration(analyze_dur),
        format_duration(report_dur)
    );

    Ok(())
}
