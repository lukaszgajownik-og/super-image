# Kryterium akceptacji M0 Szkielet

Sprawdzono 2026-11-29 na gałęzi `m0-skeleton`, commit `39790caa03c95c495fb7dc656f37721765462d7e` („M0 log: US-004”).

## Kryterium

Z `docs/roadmap.md`: **„CI zielone na trzech systemach, `rulesmith --version` działa.”**

## Werdykt: FAIL

`rulesmith --version` działa. CI nie jest zielone: na Windows pada jeden test (`us004_long_and_many_arguments`). Na Linuksie i macOS CI jest zielone. Błąd jest w teście, nie w kodzie produkcyjnym: test podaje linię poleceń dłuższą niż limit Windows, a proces `rulesmith` w ogóle się nie uruchamia (szczegóły niżej).

| Część kryterium | Wynik |
|---|---|
| CI zielone na Linuksie | PASS |
| CI zielone na macOS | PASS |
| CI zielone na Windows | **FAIL** (`cargo test`) |
| `rulesmith --version` działa | PASS (lokalnie, debug i release) |

## 1. CI na GitHubie

Przebieg: [CI #4, run 46253556631](https://github.com/lukaszgajownik-og/super-image/actions/runs/46253556631), zdarzenie `push`, gałąź `m0-skeleton`, próba 1. Start 10:41:30 UTC, koniec 10:44:02 UTC. Wynik przebiegu: **failure**.

To pierwszy przebieg CI z testami US-004. Poprzednie przebiegi na `m0-skeleton` (#1 US-003, #2 US-002, #3 US-005) były zielone na trzech systemach.

| Krok | Linux (`ubuntu-latest`) | macOS (`macos-latest`) | Windows (`windows-latest`) |
|---|---|---|---|
| Check out | success | success | success |
| Install toolchain from rust-toolchain.toml | success | success | success |
| Cache dependencies and target | success | success | success |
| Check that Cargo.lock is up to date | success | success | success |
| cargo fmt | success | success | success |
| cargo clippy | success | success | success |
| cargo test | success (36 s) | success (67 s) | **failure** (103 s) |
| Build core crates for wasm32-unknown-unknown | success | success | skipped |
| **Job** | **success** ([141316999600](https://github.com/lukaszgajownik-og/super-image/actions/runs/46253556631/job/141316999600)) | **success** ([141316999665](https://github.com/lukaszgajownik-og/super-image/actions/runs/46253556631/job/141316999665)) | **failure** ([141316999416](https://github.com/lukaszgajownik-og/super-image/actions/runs/46253556631/job/141316999416)) |

Czas jobów: Linux 58 s, macOS 1 min 53 s, Windows 2 min 29 s.

Na Windows `cargo test` zatrzymał się na pierwszej czerwonej binarce testów (`us004_blackbox`). Do tego miejsca przeszły: testy jednostkowe `rs-cli` (47), `core_lints` (8, w tym `core_crates_reject_windows_specific_file_functions`, który pierwszy raz zadziałał w CI i jest zielony), `module_boundaries` (14), `us001_acceptance` (16), `us002_acceptance` (14), `us003_ci` (15), `us003_ci_blackbox` (10), `us004_blackbox` 30 z 31. **Nie uruchomiły się na Windows:** `us004_cli`, `us005_acceptance`, `us005_claude_md`, `workspace_layout`, testy jednostkowe pozostałych crate'ów, doctesty i krok WASM. Ich wynik na Windows jest nieznany.

## 2. Lokalnie

### Sprzęt i narzędzia

- Kontener Linux (jądro 6.18.44), 4 rdzenie Intel Xeon @ 2.10 GHz, 15 GB RAM.
- `rustc 1.97.0 (2d8144b78 2026-07-07)`, `cargo 1.97.0`.
- Osobny katalog `target` w worktree. Zależności były już pobrane, kompilacja od zera w worktree.

### Build

| Polecenie | Wynik | Czas |
|---|---|---|
| `cargo build --workspace` | OK | 7,8 s |
| `cargo build --workspace --release` | OK | 9,4 s |

### `rulesmith --version`

Te same wyniki w `target/debug/rulesmith` i `target/release/rulesmith`:

| Polecenie | stdout | Kod wyjścia |
|---|---|---|
| `rulesmith --version` | `rulesmith 0.1.0` | 0 |
| `rulesmith -V` | `rulesmith 0.1.0` | 0 |
| `rulesmith --version --json` | koperta niżej | 0 |

```json
{"schema":1,"tool":"rulesmith","version":"0.1.0","command":"version","status":"ok","exit_code":0,"result":{"name":"rulesmith","version":"0.1.0"},"diagnostics":[]}
```

Koperta ma klucze `schema`, `tool`, `version`, `command`, `status`, `exit_code`, `result`, `diagnostics`. Wersja zgadza się z `[workspace.package] version = "0.1.0"`.

### `rulesmith --help`

Kod 0. Lista poleceń zawiera wszystkie 10 poleceń z PRD w kolejności z US-004: `init`, `translate`, `check`, `explain`, `fuzz`, `sim`, `goals`, `report`, `replay`, `run`, każde oznaczone `(planned)`, oraz `help`. Opcje globalne: `--json`, `-q/--quiet`, `-v/--verbose`, `--color <WHEN>`, `-h/--help`, `-V/--version`.

Niezaimplementowane polecenie (`rulesmith fuzz`): kod 69, stderr `error[E0003]: \`rulesmith fuzz\` is not implemented yet` z notą `planned for milestone M3a`. Z `--json`: koperta ze `status: "not_implemented"`, `exit_code: 69`, diagnostyką `E0003`.

### Bramka (`docs/process.md`) i `cargo metadata --locked`

| Polecenie | Wynik | Czas |
|---|---|---|
| `cargo metadata --locked --format-version 1` | OK | 0,1 s |
| `cargo fmt --all -- --check` | OK | 0,2 s |
| `cargo clippy --workspace --all-targets -- -D warnings` | OK, 0 ostrzeżeń | 4,2 s |
| `cargo test --workspace` | OK | 1 min 17 s |
| `cargo build -p rs-dsl -p rs-engine -p rs-bots --target wasm32-unknown-unknown` | OK | 0,1 s (po clippy) |
| `python3 -I tests/ci/check_workflow.py` (dodatkowo) | OK, 0 failures | — |

Testy lokalnie (Linux): **236 passed, 0 failed, 0 ignored**.

| Binarka testów | Passed |
|---|---|
| `rs-cli` testy jednostkowe | 47 |
| `core_lints.rs` | 7 |
| `module_boundaries.rs` | 14 |
| `us001_acceptance.rs` | 16 |
| `us002_acceptance.rs` | 15 (63,4 s, najdłuższa) |
| `us003_ci.rs` | 15 |
| `us003_ci_blackbox.rs` | 10 |
| `us004_blackbox.rs` | 36 |
| `us004_cli.rs` | 38 |
| `us005_acceptance.rs` | 22 |
| `us005_claude_md.rs` | 12 |
| `workspace_layout.rs` | 4 |
| Pozostałe crate'y i doctesty | 0 (puste moduły) |

Liczby różnią się między systemami przez testy zależne od platformy: `core_lints` ma na Windows 8 testów (test `#[cfg(windows)]`), `us002_acceptance` 14 (bez testu `#[cfg(unix)]`), `us004_blackbox` 31 (bez 5 testów `cfg(unix)` / `cfg(target_os = "linux")`).

## 3. Stories M0

| Story | Kryteria | Testy w repo | Wynik |
|---|---|---|---|
| US-001 Workspace z granicami modułów | 9 crate'ów, katalogi `games/`, `reference/`, `docs/`, `forbid(unsafe_code)` w rdzeniu | `crates/rs-cli/tests/us001_acceptance.rs`, `workspace_layout.rs` | PASS na 3 systemach (`us001_acceptance` zielone na Windows; `workspace_layout` na Windows nieuruchomione) |
| US-002 Test granic modułów | test na `cargo metadata` odrzuca zależność rdzenia od `rs-cli`/`rs-report`/`rs-translate`/`rs-sim`; jawna lista zależności zewnętrznych | `module_boundaries.rs`, `core_lints.rs`, `us002_acceptance.rs` | PASS na 3 systemach |
| US-003 CI na trzech systemach i WASM | macierz Linux/macOS/Windows, kroki test/clippy/fmt, osobny krok WASM | `us003_ci.rs`, `us003_ci_blackbox.rs`, `tests/ci/check_workflow.py` | Testy PASS na 3 systemach; samo CI czerwone na Windows (punkt 1) |
| US-004 Pusty CLI | `--version`, `--help` z 10 poleceniami, niezaimplementowane polecenie: komunikat i kod niezerowy | `us004_cli.rs`, `us004_blackbox.rs` | Linux, macOS: PASS. Windows: **FAIL** (`us004_long_and_many_arguments`), `us004_cli` nieuruchomione |
| US-005 CLAUDE.md i zasady pracy agentów | treść `CLAUDE.md`, szablon PR z polami story/wymagania/kryteria | `us005_claude_md.rs`, `us005_acceptance.rs`, `tests/ci/run_claude_md_commands.py` | PASS na Linuksie i macOS; na Windows nieuruchomione |

Wszystkie kryteria stories M0 są pokryte testami w repo.

## Znalezione błędy

### 1. `us004_long_and_many_arguments` przekracza limit linii poleceń Windows

- **Gdzie:** `crates/rs-cli/tests/us004_blackbox.rs:1470` (test testera z US-004, commit `5c2d773`), wywołanie w `run_with` w linii 192.
- **Kroki:** `cargo test -p rs-cli --test us004_blackbox us004_long_and_many_arguments` na Windows (job [141316999416](https://github.com/lukaszgajownik-og/super-image/actions/runs/46253556631/job/141316999416)).
- **Oczekiwane:** test zielony na trzech systemach.
- **Faktyczne:** panika `failed to start rulesmith: Os { code: 206, kind: InvalidFilename, message: "The filename or extension is too long." }`. Test podaje argument z 100 000 znaków, a w ostatnim przypadku 20 000 argumentów (`--arg0` … `--arg19999`, około 190 000 znaków). `CreateProcessW` przyjmuje linię poleceń do 32 767 znaków, więc system odmawia uruchomienia procesu, zanim `rulesmith` cokolwiek przeczyta. Na Linuksie i macOS limit (`ARG_MAX`) jest dużo większy i test przechodzi.
- **Kod produkcyjny:** nie jest winny. Test nie sprawdza zachowania `rulesmith` na Windows, tylko pada na `expect` w harnessie.
- **Proponowana poprawka (do decyzji orkiestratora):** na Windows zmniejszyć rozmiary tak, żeby cała linia poleceń zmieściła się w 32 767 znakach (np. argument 30 000 znaków i 2 000 argumentów `--argN` przez `cfg!(windows)`), zachowując obecne wartości na Linuksie i macOS. Po poprawce trzeba ponownie uruchomić CI, bo na Windows nie wykonały się dotąd `us004_cli`, `us005_*`, `workspace_layout` i krok WASM.
