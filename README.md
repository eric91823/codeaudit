# codeaudit

A fast, parallel CLI utility written in Rust that recursively scans a codebase for source files exceeding a line-count threshold and generates a structured Markdown or JSON refactoring report.

## Features

- **Parallel Scanning & Fast-Path Filtering:** Walks directories with `ignore` and analyzes candidate files across threads via `rayon`, skipping deep metric parsing for files at or below the line threshold.
- **Smart Exclusions:** Honors `.gitignore`, global gitignore, and `.git/info/exclude` out of the box, alongside built-in ignores for common build and environment directories (`node_modules`, `.venv`, `target`, `dist`, `__pycache__`, etc.).
- **Language-Aware Metrics:** Extracts code lines, comment lines (including Python docstrings and JS/TS block comments), blank lines, functions, classes/types/interfaces, imports, `TODO`/`FIXME`/`HACK`/`XXX` markers, file size, and maximum line length.
- **Flexible Output & Sorting:** Outputs human-readable Markdown tables or machine-readable JSON, sorted by total lines, code lines, function count, or TODO count.

## Installation

Build and install from source using Cargo:

```bash
cargo install --path .
```

Or build a release binary directly:

```bash
cargo build --release
# Binary will be located at ./target/release/codeaudit
```

## Usage

Audit Python files in the current directory exceeding 300 lines (default behavior):

```bash
codeaudit
```

Audit a TypeScript/JavaScript project with a 250-line threshold and sort by function count:

```bash
codeaudit ./src -l web -m 250 --sort-by functions -o frontend_audit.md
```

Audit Rust and TOML files by explicit extension and output JSON:

```bash
codeaudit . -e rs,toml -f json -o audit.json
```

Exclude specific directories or glob patterns:

```bash
codeaudit . -l py -x migrations,tests,"*_generated.py"
```

## CLI Options

| Flag | Short | Default | Description |
| :--- | :--- | :--- | :--- |
| `[BASE_DIR]` | | `.` | Root directory to recursively scan. |
| `--lang <LANG>` | `-l` | `py` (if no `-e`) | Language presets (`py`, `ts`, `js`, `web`). Comma-separated or repeatable. |
| `--extensions <EXTS>` | `-e` | | Explicit file extensions without leading dots (e.g., `rs,go,py`). |
| `--exclude <PATTERNS>` | `-x` | | Directory names or glob patterns to ignore. Comma-separated or repeatable. |
| `--max-lines <NUM>` | `-m` | `300` | Line threshold; files with strictly **more** than this count are flagged. |
| `--output <PATH>` | `-o` | `audit_report.md` | Destination path for the generated report. |
| `--format <FORMAT>` | `-f` | `md` | Report format: `md` or `json`. |
| `--sort-by <METRIC>` | | `lines` | Sort flagged files descending by `lines`, `code`, `functions`, or `todos`. |
| `--no-default-excludes` | | `false` | Disable built-in directory exclusions (`node_modules`, `.venv`, `target`, etc.). |
| `--no-gitignore` | | `false` | Do not respect `.gitignore` rules during directory traversal. |
| `--help` | `-h` | | Print help information. |
| `--version` | `-V` | | Print version information. |
| `--no-tests` | | `false` | Exclude test directories (`tests/`, `__tests__/`) and test files (`test_*`, `*_test.*`, `*.test.*`, `*.spec.*`). |

## Language Presets & Metrics

When `--lang` (`-l`) is used, presets expand to the following extensions:

- **`py` / `python`:** `.py`, `.pyi`
- **`ts` / `typescript`:** `.ts`, `.tsx`, `.mts`, `.cts`
- **`js` / `javascript`:** `.js`, `.jsx`, `.mjs`, `.cjs`
- **`web` / `ts/js` / `js/ts`:** All TypeScript and JavaScript extensions listed above.

Any other extension passed via `-e` (or `-l`) falls back to **Generic** mode, which tracks total lines, blank lines, `#`/`//` comments, code lines, TODOs, file size, and max line length.

## Example Report Output

```markdown
# Directory Walk & Code Audit Report

- **Generated:** 2026-12-06 08:30:00
- **Base Directory:** `/workspace/project`
- **Targeted Extensions:** `py, pyi`
- **Threshold:** `> 300` total lines
- **Files Scanned:** 42
- **Files Flagged (> threshold):** 2

## Flagged Files Breakdown

| File | Total | Code | Comments | Blank | Funcs | Classes/Types | Imports | TODOs | Size (KB) | Max Line |
| :--- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `app/services/billing.py` | 512 | 389 | 58 | 65 | 19 | 3 | 14 | 4 | 18.42 | 112 |
| `app/api/routes.py` | 348 | 271 | 31 | 46 | 14 | 1 | 11 | 1 | 12.15 | 98 |
```

### Example run:
``` bash
codeaudit "t:\Users\esupp\source\repos\filevine-letters" --no-tests
```


---





Both layers can be timed independently using `std::time::Instant` (a monotonic clock for low-overhead benchmarking in Rust) and `[System.Diagnostics.Stopwatch]` in PowerShell (which preserves console output unlike `Measure-Command`). This gives you a breakdown of Rust's internal phase timings alongside the total PowerShell end-to-end overhead.



## 3. Sample Output

When you run `audit-code C:\Projects\my-api -Lang py`, you will see all three timing layers side by side:

```text
Scanned 412 files | Flagged 14 files (> 300 lines) | Saved to audit_report.md
[Rust Timing] Total: 18.42 ms (Walk: 6.10 ms | Analyze: 11.45 ms | Report: 0.87 ms)
[PS -> Rust Process] 39.84 ms
[PowerShell Total] 46.12 ms

```

The difference between `[Rust Timing] Total` and `[PS -> Rust Process]` shows your Windows process startup cost, while `[PowerShell Total]` captures the entire wrapper function execution. You can also reuse `Measure-ExecutionTime -Label "My Task" { ... }` anywhere else in your PowerShell sessions.
