# Integration Tracker

A small desktop app (Tauri 2 + Rust + SQLite) that replaces the integration
tracking spreadsheet. Runs on Windows and macOS. All data stays on the
computer in one SQLite file.

## What it does

- **Packages**: list, search, filter, sort; change a stage right in the list; open a package to edit everything, assign people and see its stage history.
- **People**: add employees and assign them to packages (from either side).
- **Dashboard**: % done, open/blocked/high-severity counts, packages by stage, workload by person, open packages by severity, progress over time, and a "needs attention" list. Everything is clickable through to the filtered package list.
- **Import**: reads the original spreadsheet (saved as CSV) or this app's own export, cleans it, and shows a preview of every change before applying.
- **Export & reports**: full CSV export (re-importable), a PDF status report, and a CSV status report.
- **Settings**: check for updates, back up the database, light/dark theme.

## Stages and severity

Stages, in order: Not started, Scripts in development, Waiting on vendor,
Blocked, Ready for testing, In testing, No issues (done). They're defined once
in `src-tauri/src/model.rs`; the UI reads them from there. The order also sets
the chart colours (checked for colour-blind contrast), so if you add a stage,
add a matching `--sN` colour in `ui/styles.css`.

Severity: High, Medium, Low, None, or not set.

## How the spreadsheet import cleans data

See the comment at the top of `src-tauri/src/import.rs`. In short: Windows
encoding fixed, spacing tidied, "Elucian" → "Ellucian", L/M/H → Low/Medium/High,
"no issues" (any casing) → None, free-text Status mapped to a stage (with the
original kept in the notes when it says more), notes pulled out of names, the
pipeline name split off the version, and the two SFTP columns merged.
Packages are matched by name (case-insensitive), so importing again updates
rather than duplicates.

## Develop

You need Rust (https://rustup.rs) and Node.js 20+. On Windows also the
"Desktop development with C++" workload from Visual Studio Build Tools; on Mac,
`xcode-select --install`.

```bash
npm install
npm run dev      # run the app with live reload of the ui/ folder
npm test         # Rust unit tests, including an import of the real sheet
npm run build    # installer for the computer you're on
```

The UI is plain HTML/CSS/JS in `ui/` (no bundler). jsPDF and jsPDF-AutoTable
are vendored in `ui/vendor/` (jspdf 4.2.1, jspdf-autotable 5.0.9).

## Layout

```
ui/                 index.html, styles.css, app.js (screens), report.js (PDF)
src-tauri/src/
  lib.rs            Tauri commands
  db.rs             SQLite schema, migrations, queries, analytics, import apply
  import.rs         CSV parsing and cleanup (unit tested)
  export.rs         CSV export and CSV report
  model.rs          shared types, stage and severity lists
src-tauri/tests/    sample-sheet.csv (made-up rows with the same quirks as the real sheet)
.github/workflows/  release.yml: Windows + Mac builds and auto-update files
docs/               SHIPPING.md (releases and updates), BOSS-GUIDE.md
```

## Data location

`tracker.db` in the app-data folder:
- Windows: `%APPDATA%\edu.shu.integrationtracker\`
- macOS: `~/Library/Application Support/edu.shu.integrationtracker/`

Schema changes go in `MIGRATIONS` in `db.rs` (append only); they run
automatically when a new version starts, so updates keep existing data.
