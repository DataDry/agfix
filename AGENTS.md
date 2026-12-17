# AGENTS.md

Guidance for AI agents working in this repo. Read before changing code or running commands.

## What this is

`agfix` — a Windows-only Rust CLI (two binaries, no library consumers) that strips the
region gate from the Antigravity CLI (`agy.exe`) by same-length protobuf field-name
renames, plus network diagnostics and v2rayN/xray/sing-box routing-rule snippets.
The second binary, `agy-wrapper`, is a PATH shim installed as `agy.exe` that
re-patches the real binary after silent self-updates, then execs it.
Local git repo: remote `origin` (git@github.com:DataDry/agfix.git), no CI; work happens on branch `agfix-impl`.

## Commands

- Build: `cargo build --release` → `target\release\agfix.exe` + `target\release\agy-wrapper.exe`
  (wrapper-install copies both into `%AGFIX_HOME%\bin`, plus the shim as `agy.exe`; see the invariants below)
- Test: `cargo test` (91 tests: 60 unit + 31 integration). Single file: `cargo test --test patch_flow`; single test: `cargo test <name>`
- Lint: `cargo clippy --all-targets` must stay at 0 warnings (project standard, enforced by convention)

## Test quirks

- Unit tests are in-module (`src/**/*_tests.rs`); integration tests live in `tests/`
  (`patch_flow`, `status_flow`, `restore_flow`, `clean_flow`, `rules_snap`, `wrapper_flow`).
- Integration tests isolate all state via the `AGFIX_HOME` env var (see `src/paths.rs`)
  guarded by a per-file `static ENV_LOCK: Mutex<()>`. Env vars are process-global: never
  remove those locks or add new env-dependent tests to the same binary without one.
  Tests must never touch the real `%LOCALAPPDATA%` state.
- Exception: `lock_tests` and `wrapper_tests` do NOT set env vars — unit tests share one
  process, so they inject the lock home / override path via function arguments instead
  (`with_patch_lock_at`, `acquire_at`). Keep it that way; don't add env-dependent unit
  tests without the same reasoning.
- `wrapper_flow` stands in the "real agy" with a COPY of the agfix binary (exit 2 on no
  args, carries our own `ineligible` literals so `run_patch` can genuinely patch it);
  never point `AGY_REAL_EXE` at the harness binary itself — the wrapper keys the journal
  by the real path and would patch the test artifact.
- `clean_flow` follows the same AGFIX_HOME + ENV_LOCK pattern; its lock is
  poison-tolerant (`unwrap_or_else(|e| e.into_inner())`) so one panicking test does
  not cascade PoisonErrors through the rest. Its manual-sweep tests hash the real
  agy via the `agy_exe()` net (~0.5 s each) — read-only, by design.
- Quirk: `src/cli_tests.rs` is **orphaned** — no `mod cli_tests` declaration exists
  anywhere, so its tests never compile or run. Check whether they still match the current
  CLI before wiring the module in.

## Patch design invariants (verified in code — don't break)

- Same-length byte renames only: offsets/PE layout stay untouched, revert is byte-exact.
- `count`/`replace_all_same_len` boundary rule: a match must NOT be followed by `_`
  (protects the `ineligible_tiers` prefix from the shorter `ineligible` needle).
- The target word is random per patch (`patch::pick_rename`): one letter at one position,
  never at `SIGNATURE_POS = 3` — that is where the publicly known `inexigible` signature
  puts its 'x', so the stock 'l' must stay there. Rationale: a scanner
  matching the exact string `inexigible` would flag every patched binary.
- The generated word is recorded in the journal (`Entry.renamed_to`, `Option<String>` with
  serde default for legacy lines). `status`/`plan_for` recover it from the newest "patch"
  entry for the file. Accepted degradation: without the journal a patched binary reads as
  `NotApplicable`; `unpatch` still works because it matches backups by sha, not by word.
- Generated words are collision-guarded against content already in the binary
  (`pick_noncolliding` + splitmix64 reseed).
- All patch writes go through `lock::with_patch_lock` (lockfile `patch.lock` under
  `AGFIX_HOME`, create_new, 60 s stale threshold, 15 s deadline): two racing writers
  would each pick a different random word. Keep the body under the lock; user-facing
  error strings keep their `run_patch` prefixes. `acquire_at` creates the home dir
  first — on a fresh machine `%LOCALAPPDATA%\agfix` does not exist yet, and without
  this the first `patch`/`clean` dies with a bare os error 3.
- Backup hygiene (`src/clean.rs`, CLI `agfix clean [--dry-run]`): a backup survives
  iff its `meta.patched_sha` matches the current sha of a file on disk — journal
  paths plus, for the manual sweep only, `paths::agy_exe()` (lost-journal net).
  Best-effort hooks in `run_patch`/`run_unpatch`: errors ignored, cleanup can never
  fail the host operation; the hooks pin the fresh sha so a failed journal append
  cannot get the new backup pruned. Sweeps (`run`/`prune_after`) run under the patch
  lock (review I-1): without it a sweep could hash a stock target mid-rename and
  delete the fresh backup whose `patched_sha` was not yet on disk. Hook callers
  ignore lock errors, so contention can only delay pruning. Unusable meta.json →
  kept, never guessed. Journal `file` fields MUST be absolute (review C-1):
  `run_patch` joins a relative `--file` onto `current_dir()` before journaling
  (plain join, NOT canonicalize — the Windows `\\?\` prefix would desync the
  wrapper/journal exact-string matching), and `sweep_inner` refuses to prune at
  all while any journal entry is relative. Any new journal-writing path must
  honor this or `clean` can delete the only rollback.
- `wrapper-install` copies THREE files into `%AGFIX_HOME%\bin` (which leads the user
  PATH): `agy-wrapper.exe`→`agy.exe` (shim), `agy-wrapper.exe`→`agy-wrapper.exe`
  (source kept so the installed dir re-syncs itself), `agfix.exe`→`agfix.exe` (CLI on
  PATH, works without cd). All sha-verified, skipped when identical; running the
  installed agfix.exe re-copying onto itself is a no-op. Update flow: rebuild, then
  run `target\release\agfix.exe wrapper-install` from the BUILD dir. `wrapper-uninstall`
  strips PATH first, then deletes all three best-effort — a file locked by a running
  process (this very agfix.exe when uninstall comes from the installed copy) is
  reported as a leftover, not a failure.
- The wrapper (`src/bin/agy-wrapper.rs`) resolves the target via `paths::agy_real_exe`,
  never `paths::agy_exe` — once installed, PATH resolves `agy` to the shim itself.
  Conversely, `agy_exe()` (agfix's own patch/status/detect target resolution) SKIPS
  `<agfix_home>\bin` so those commands never inspect or patch the shim; without the
  skip, agfix would operate on its own launcher after `wrapper-install`.
  Test override: `AGY_REAL_EXE`. Error policy: patch failure is fail-closed (refuse to
  exec stock); wrapper-internal failures that leave a runnable target are fail-open with
  a stderr warning. All wrapper diagnostics go to stderr only — stdout belongs to real agy.

## Dependencies (whitelist is deliberate)

serde, serde_json, sha2, rustls, webpki-roots. No clap (hand-rolled parsing in `cli.rs`),
no rand (std-only entropy: `RandomState` + nanosecond clock). rustls stays on the
aws-lc-rs default provider — `ring::default_provider()` is deprecated upstream (0.23.48+);
this deviation from the original plan is recorded in the SDD ledger. Consequence:
fresh-machine builds need a cmake/C toolchain.

## Live operations — permission required

- The real binary is `%LOCALAPPDATA%\agy\bin\agy.exe`. **Never** run `patch`/`unpatch`
  against it, or `endpoint --set`, without explicit per-action user go-ahead. Past
  go-aheads were scoped to specific actions; a new action needs a new ask.
- Same rule for wrapper bring-up: `wrapper-install` (copies the shim, edits the user
  PATH registry) and `wrapper-uninstall` each need their own go-ahead.
  `AGY_CLI_DISABLE_AUTO_UPDATE` is already removed (registry verified clean on
  2026-12-17; README treats it as historical): the wrapper is proven live, so
  auto-updates are allowed again — the shim re-patches after each silent update.
- State lives in `%LOCALAPPDATA%\agfix\`: `journal.jsonl`, `backups/<orig-sha>/agy.exe.orig`
  + `meta.json` (meta.json holds `patched_sha`; unpatch matches the *current* file sha
  against it).
- A running `agy.exe` locks the image: OS errors 5/32/33 are decorated with "close agy"
  guidance (`lock_hint`); `--force-kill` uses tasklist/taskkill.
- `std::fs::rename` over an existing file is atomic on Windows — do not reintroduce a
  remove+rename fallback (it masked errors and left the target briefly missing; review I-3).

## User rules (hard constraints from the repo owner)

- Communicate with the user in Russian.
- No third-party content on the machine without explicit per-case permission — even
  read-only webfetch persists large outputs to harness storage. Ask every single time;
  when in doubt, forbid rather than allow.
- Plan/design artifacts go in `C:\Users\Aleksey\.opencode\plan` (outside the repo):
  research notes, implementation plan, network-layer conclusions.
- SDD ledgers live in `.superpowers/sdd/<plan-name>/progress.md` (gitignored, one
  directory per implementation plan — e.g. `agfix-implementation-plan`,
  `agy-wrapper-implementation-plan`, `agy-backup-cleanup-implementation-plan`);
  they record rulings and task outcomes — append to the active plan's ledger when
  completing work.

## Repo conventions

- Rust edition 2024; comments/doc-comments in English; commit messages lowercase
  imperative subject + body recording rulings and review findings (I-x/M-x refs).
- Commit per completed task or TDD stage; keep `cargo test` + clippy green before committing.
- `README.md` is user-facing (Russian) — update it whenever patch behavior changes.
