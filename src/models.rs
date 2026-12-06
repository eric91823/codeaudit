use serde::Serialize;

#[derive(Copy, Clone, Debug, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum FileFlavor {
    Python,
    JsTs,
    Generic,
}

#[derive(Debug, Serialize)]
pub struct FileMetrics {
    pub path: String,
    pub extension: String,
    pub flavor: FileFlavor,
    pub size_kb: f64,
    pub total_lines: usize,
    pub code_lines: usize,
    pub comment_lines: usize,
    pub blank_lines: usize,
    pub functions: usize,
    pub classes_or_types: usize,
    pub imports: usize,
    pub todos: usize,
    pub max_line_length: usize,
}

#[derive(Debug, Serialize)]
pub struct ExecutionTimings {
    pub walk_ms: f64,
    pub analyze_ms: f64,
    pub total_ms: f64,
}

#[derive(Debug, Serialize)]
pub struct AuditReport {
    pub generated_at: String,
    pub base_dir: String,
    pub max_lines_threshold: usize,
    pub targeted_extensions: Vec<String>,
    pub total_matching_files_scanned: usize,
    pub files_flagged: usize,
    pub files_skipped_unreadable: usize,
    pub timings: ExecutionTimings,
    pub flagged_files: Vec<FileMetrics>,
}

pub enum ScanOutcome {
    Flagged(FileMetrics),
    BelowThreshold,
    Unreadable,
}
