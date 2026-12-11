# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Changed

- **Markdown file format 2** ([ADR 0025](docs/adr/0025-markdown-file-as-source-of-truth.md), [format reference](docs/markdown-format.md)) - the file is the data. One marked block per section (`summary:<model>`, `notes`, `pasted:<n>`, `transcript:audio`) in a new order (summaries, notes, pasted summaries, transcript), English titles, block-style lists, `sources` and `mynota_format: 2` in the front matter. A file in the old format moves to the new one when it is rewritten and nothing is lost; otherwise (text of yours outside the markers, an edited block) it is left as it is and the meeting says so. Reading the file for display comes later.

### Fixed

- **The Markdown export no longer overwrites what Mynota did not write** - a summary filled in by a note-taking tool, a changed `status` or `tags`/`speakers` lists are kept: each part of the file (every block, every front matter key Mynota owns) is rewritten only while it still holds what Mynota wrote last, and the meeting shows which parts were edited elsewhere. An existing file is never replaced whole any more: a file without Mynota markers is left untouched and the export goes to a numbered name. A file with a UTF-8 byte order mark is accepted and keeps it. A file moved inside the export folder is followed instead of duplicated, the file is read again just before it is replaced, and notes are exported a few seconds after typing stops instead of at every save.

## [0.8.0-beta.3] - 2026-11-24

### Changed

- **No recording without system audio** - a meeting that needs system audio no longer starts when that audio cannot be captured: a blocking dialog explains why and offers the permission. If system audio drops during a recording, a blocking dialog asks to stop it. A system-only capture shows a "no microphone" warning.

## [0.8.0-beta.2] - 2026-11-04

### Added

- **Meeting language and remote speakers** - pick the language and the number of remote speakers before recording; segments transcribed in another language are flagged.
- **Several summaries in one pass** - tick several summary tabs and fill them from one read of the transcript, or import a report written by an outside assistant (copyable prompt provided).
- **Skills in Settings** - edit the skills behind the summary tabs.
- **Reattach to a running summary** - a summary still running is picked up again after the window reloads.

### Changed

- The single-template full report and its prompt button are replaced by the several-summaries pass.
- Over-segmented speaker clustering is merged down to the announced remote speaker count.

### Fixed

- The summary stream no longer makes the webview run out of memory.

## [0.8.0-beta.1] - 2026-11-02

### Added

- **Meeting hub** - Mynota now reads as a meeting notebook: each meeting keeps its notes, pasted summaries and exported file together. See ADR 0022.
- **Linked export file** - a meeting remembers its exported Markdown file, shows where it is, lets you relink it and can look for a moved file on demand.
- **My notes** - a notes panel with time-stamped quick notes taken during or after the meeting.
- **Pasted summaries** - paste a summary written elsewhere under a label and keep it with the meeting.
- **Free the audio** - delete the audio of a meeting and keep its transcript and notes, one meeting at a time or by age (Settings).
- **Archived meetings** - the exported Markdown file says `status: archived` for an archived meeting.
- **Markdown preview** - the notes can be previewed as formatted Markdown.
- **Vocabulary** - a user dictionary (Settings > Vocabulary) to fix words the speech model gets wrong.
- **New logo** - a provisional logo and a regenerated icon set. Logo sketches are in `brand/proposals`.

### Changed

- Settings are grouped by theme in three tabs.

### Fixed

- Breaths and empty decodes no longer end up in the transcript.

## [0.7.0-beta.4] - 2026-11-01

### Added

- **Interface in English and French** - every screen is translated, with a language setting (Settings > Interface language). The four built-in summary templates are shown in the interface language.
- **Summary server** - summaries can be written by an Ollama server on your own network instead of the local model (Settings > Summary server). Private addresses and plain http only; only text is sent. See ADR 0021.

### Changed

- The interface runs on Angular 22 (Node 22 is required to build it).
- The welcome screen adapts to longer wording.
- A missing summary model is reported as a missing model, not as a meeting that cannot be found.

## [0.7.0-beta.3] - 2026-10-30

### Fixed

- **Model download on Windows** - the download script failed at once because it was started from a `\\?\C:\...` path that PowerShell cannot take the parent of. The app now passes a plain path, and the script no longer depends on it.

## [0.7.0-beta.2] - 2026-10-30

### Fixed

- **Model download** - a failed download now shows the end of the script's output under the button, and the output is kept in `download-<name>.log` in the models folder. The PowerShell window no longer flashes, and the progress bar that slowed downloads is off.
- The onboarding screen no longer says "Mac".

### Changed

- **Placeholder logo and icons**: a plain black square replaces Myna's logo, which a fork cannot reuse.
- Shorter README and a usage guide rewritten for Mynota.

## [0.7.0-beta.1] - 2026-10-29

First Mynota beta, a fork of Myna. Windows only for now; the installer is not code-signed.

### Added

- **Windows capture** - microphone and system audio (WASAPI loopback) as two tracks, with nothing decoded while recording.
- **Transcription after the recording** - at low priority, with the language detected per segment.
- **Markdown export** - one file per meeting with a front matter and timestamped speaker lines, written automatically to a folder chosen in Settings.
- **Optional, selectable summary model** - the summary model is no longer required to get started.

### Changed

- **Renamed to Mynota.** The default data folder is now `~/mynota` (`%USERPROFILE%\mynota` on Windows). To reuse models already downloaded for Myna, copy its `models` folder into the new one or set `MYNA_MODELS_DIR`.
- **Update checks** read this repository's releases instead of the upstream project's. They stay off until you turn them on.
- The macOS-only notes in the update dialogs now show on macOS only.
## [0.3.0] — 2026-09-07

### Added

- **Custom per-template prompts** — get/set/reset a custom prompt per
  summary template via new commands, with persisted preferences and a
  template-prompt dialog.
- **Summary search and markdown rendering** — search within a summary
  and view it rendered as markdown.

## [0.2.6] — 2026-09-04

### Fixed

- **Update check retries soon after failure** — `last_check_at` is now
  stamped only on success, so transient failures retry instead of
  waiting out the 24h throttle; granting update consent from settings
  triggers an immediate check.
- **Update-available banner shine** — the available-state banner
  headline gets an animated shine treatment.

## [0.2.5] — 2026-09-04

### Fixed

- **Relaunch macOS bundle on update restart** — restart now reopens the
  installed Myna.app bundle instead of the updater staging copy, with a
  guard against double-restart.

## [0.2.4] — 2026-09-04

### Fixed

- **Onboarding download stays visibly alive** — the first-launch model
  download progress no longer stalls silently; status remains visible
  until all artifacts land.

## [0.2.3] — 2026-09-04

### Added

- **Resizable sidebar splitter** — the meeting-list sidebar is now
  resizable, with layout preferences persisted across launches.
- **Summary regenerate with instructions** — re-run a summary with
  extra guidance via a dialog, plus per-meeting summary guidelines.
- **Delete-summary use case** — remove a generated summary from the
  meeting detail pane.
- **Capture resilience supervisor** — a supervisor plus segmented
  recorder coverage keeps recordings going across device
  interruptions.

### Fixed

- **Bluetooth mic selection and stop-landing behavior** — choosing a
  Bluetooth microphone and the landing state after stopping a
  recording now behave correctly.

### Changed

- **Summarization model upgraded 3B → 7B** — summaries now use
  Qwen2.5-7B-Instruct (Q4_K_M, ≈4.7 GB, sharded GGUF) instead of
  Qwen2.5-3B-Instruct, for noticeably richer key points and action
  items (ADR 0013). Existing installs see the model as missing on
  first launch and are re-prompted to download it in-app. Summaries
  run on demand and can take up to ~1 minute for a 30-minute
  meeting; a 12–16 GB Mac is now the practical floor. The old 3B
  model is left in place — remove it manually with
  `rm -rf ~/myna/models/qwen2.5-3b-instruct`.

## [0.2.2] — 2026-09-03

### Added

- **Settings menu and modal** — a native "Settings…" item in the macOS
  app menu (⌘, / Ctrl+, accelerator) and a title-bar gear button open an
  in-app Settings modal. It surfaces only real, working settings: opt-in
  update checks and the default summary language.
- **Event-name drift guard** — a Rust↔TypeScript parity test
  (`event_parity.rs`) fails the build when the UI's frozen event list and
  the Rust event constants diverge, mirroring the existing command-parity
  guard.

### Changed

- **Speaker detection is now manual-only** — stopping a recording no
  longer auto-runs diarization; trigger it from the "Detect speakers"
  button in the meeting detail pane (ADR 0009).
- **Custom application menu** — the default Tauri menu is replaced with an
  equivalent one (all predefined items, including the Edit clipboard roles,
  reproduced item-for-item) plus the new "Settings…" entry.

### Fixed

- **Modal backdrop keyboard handling** — Enter and Space now dismiss the
  Settings and About modals only when the backdrop itself is focused, so
  activating a control inside the dialog no longer closes it.

## [0.1.0] — 2026-09-01

### Added

- **Local speech-to-text** — transcribe offline via Parakeet-TDT v3
  (ONNX, 25 European languages).
- **Local LLM summarization** — generate summaries with
  Qwen2.5-3B-Instruct (GGUF via embedded llama.cpp); no cloud
  service required.
- **Dual-track audio capture** — record microphone and system
  audio separately (macOS 14.4+), with speaker attribution for
  user vs. remote participants.
- **Graceful audio fallback** — older macOS versions automatically
  fall back to microphone-only capture.
- **Transcript editing** — fix transcription errors by editing
  segments directly in the transcript view.
- **Speaker management** — rename and manage speaker labels in
  transcripts and summaries.
- **Meeting library** — browse, search, rename, and delete past
  recordings; view transcripts and summaries.
- **Template-driven summaries** — four built-in templates (Key
  Points, Action Items, Meeting Notes, Decisions) plus
  user-extensible JSON templates.
- **Multi-language summaries** — generate summaries in your choice
  of language (same AI model handles translation).
- **In-app model download** — fetch Parakeet-TDT, Qwen2.5, and
  Silero VAD with live progress and cancel support (~2.6 GB, one
  time).
- **Tauri 2 desktop shell** — native macOS webview, Rust backend,
  small binary, no JavaScript/Electron overhead.
- **100% local, zero cloud** — transcripts, summaries, and
  recordings live only on your disk (`~/myna/`); no telemetry, no
  data collection.
- **MIT-licensed** — fully open-source; read and modify the code.

### Known Limitations

- **Unsigned build** — v0.1.0 is ad-hoc signed but not notarized
  by Apple (Developer ID pending). macOS will quarantine the app
  on first download. Users must run
  `xattr -dr com.apple.quarantine /Applications/Myna.app` to allow
  execution. See README for details.
- **Opt-in update checks, no auto-install** — v0.1.0 includes optional update checks
  (off by default; once per 24 h if enabled). Myna notifies you when a new version
  exists but never downloads or installs updates automatically. This is because
  the ad-hoc signing changes code identity per release, which revokes macOS
  microphone permissions. Once Developer ID certificate is obtained, auto-install
  can be revisited.
- **macOS 14.4+ only** — system audio capture (dual-track and
  mixed modes) requires macOS 14.4 or newer. Older versions fall
  back to microphone-only recording.
- **Code identity changes per release** — because builds are
  ad-hoc signed, the code-identity changes with each release.
  macOS will re-prompt for microphone permission after each
  update.
- **Windows & Linux unverified** — Tauri 2 and the codebase
  support cross-platform builds, but only macOS has been tested.
  Windows and Linux builds are not recommended for production use
  yet.
