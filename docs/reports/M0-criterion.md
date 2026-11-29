# Kryterium akceptacji M0 Szkielet

Sprawdzono 2026-11-29 na gałęzi `m0-skeleton` w dwóch podejściach:

1. commit `39790caa03c95c495fb7dc656f37721765462d7e` („M0 log: US-004”), przebieg CI #4: **FAIL**;
2. commit `908c99140410c599812583ff78dffc35ae4c91c7` („Merge orchestration docs into m0-skeleton”), przebieg CI #6, po poprawce testu `f4dbdf3`: **PASS**.

Między tymi commitami zmieniły się tylko `crates/rs-cli/tests/us004_blackbox.rs`, `.claude/agents/tester.md`, `docs/handoff.md` i `docs/status.md`. Kod produkcyjny jest ten sam.

## Kryterium

Z `docs/roadmap.md`: **„CI zielone na trzech systemach, `rulesmith --version` działa.”**

## Werdykt: PASS

Werdykt dotyczy commita `908c991`.

| Część kryterium | #4 (`39790ca`) | #6 (`908c991`) |
|---|---|---|
| CI zielone na Linuksie | PASS | PASS |
| CI zielone na macOS | PASS | PASS |
| CI zielone na Windows | **FAIL** (`cargo test`) | PASS |
| `rulesmith --version` działa | PASS (lokalnie, debug i release) | PASS (lokalnie, debug i release) |

## 1. CI na GitHubie

Workflow `CI` (`.github/workflows/ci.yml`, id 434504377), zdarzenie `push`, gałąź `m0-skeleton`. Przebiegi #1 (US-003), #2 (US-002) i #3 (US-005) były zielone na trzech systemach. Przebieg #4 to pierwszy przebieg z testami US-004.

### Przebieg #4: FAIL

[CI #4, run 46253556631](https://github.com/lukaszgajownik-og/super-image/actions/runs/46253556631), commit `39790ca`, próba 1, od 10:41:30 do 10:44:02 UTC. Wynik: **failure**.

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
| **Job** | **success** ([141316999600](https://github.com/lukaszgajownik-og/super-image/actions/runs/46253556631/job/141316999600)), 58 s | **success** ([141316999665](https://github.com/lukaszgajownik-og/super-image/actions/runs/46253556631/job/141316999665)), 1 min 53 s | **failure** ([141316999416](https://github.com/lukaszgajownik-og/super-image/actions/runs/46253556631/job/141316999416)), 2 min 29 s |

Na Windows padł `us004_blackbox::us004_long_and_many_arguments` (błąd 1 niżej). `cargo test` zatrzymał się na tej binarce, więc na Windows nie uruchomiły się `us004_cli`, `us005_acceptance`, `us005_claude_md`, `workspace_layout`, testy jednostkowe pozostałych crate'ów, doctesty ani krok WASM.

### Przebieg #6: PASS

[CI #6, run 46254317848](https://github.com/lukaszgajownik-og/super-image/actions/runs/46254317848), commit `908c991`, próba 1, od 10:51:01 do 10:53:31 UTC. Wynik: **success**. Przebieg #5 nie dotyczy gałęzi `m0-skeleton`.

| Krok | Linux (`ubuntu-latest`) | macOS (`macos-latest`) | Windows (`windows-latest`) |
|---|---|---|---|
| Check out | success | success | success |
| Install toolchain from rust-toolchain.toml | success | success | success |
| Cache dependencies and target | success | success | success |
| Check that Cargo.lock is up to date | success | success | success |
| cargo fmt | success | success | success |
| cargo clippy | success | success | success |
| cargo test | success (50 s) | success (1 min 43 s) | success (1 min 36 s) |
| Build core crates for wasm32-unknown-unknown | success | success | success |
| **Job** | **success** ([141319374338](https://github.com/lukaszgajownik-og/super-image/actions/runs/46254317848/job/141319374338)), 1 min 10 s | **success** ([141319374353](https://github.com/lukaszgajownik-og/super-image/actions/runs/46254317848/job/141319374353)), 2 min 18 s | **success** ([141319374137](https://github.com/lukaszgajownik-og/super-image/actions/runs/46254317848/job/141319374137)), 2 min 28 s |

Testy w przebiegu #6, z logów jobów:

| Binarka testów | Linux | macOS | Windows |
|---|---|---|---|
| `rs-cli` testy jednostkowe | 47 | 47 | 47 |
| `core_lints.rs` | 7 | 7 | 8 |
| `module_boundaries.rs` | 14 | 14 | 14 |
| `us001_acceptance.rs` | 16 | 16 | 16 |
| `us002_acceptance.rs` | 15 | 15 | 14 |
| `us003_ci.rs` | 15 | 15 | 15 |
| `us003_ci_blackbox.rs` | 10 | 10 | 10 |
| `us004_blackbox.rs` | 37 | 34 | 32 |
| `us004_cli.rs` | 38 | 38 | 38 (pierwszy raz na Windows) |
| `us005_acceptance.rs` | 22 | 22 | 22 (pierwszy raz na Windows) |
| `us005_claude_md.rs` | 12 | 12 | 12 (pierwszy raz na Windows) |
| `workspace_layout.rs` | 4 | 4 | 4 (pierwszy raz na Windows) |
| Pozostałe crate'y i 9 doctestów | 0 | 0 | 0 (pierwszy raz na Windows) |
| **Razem** | **237 passed** | **234 passed** | **232 passed** |

Na żadnym systemie nie było testu czerwonego ani pominiętego (`failed` 0, `ignored` 0). Liczby różnią się przez testy zależne od platformy:

- `core_lints`: test `#[cfg(windows)]` działa tylko na Windows;
- `us002_acceptance`: test `#[cfg(unix)]` nie działa na Windows;
- `us004_blackbox`: 3 testy `cfg(target_os = "linux")` działają tylko na Linuksie, 2 testy `cfg(unix)` działają na Linuksie i macOS.

Na Windows przeszły oba testy z poprawki: `us004_long_and_many_arguments` i `us004_windows_argument_sizes_fit_the_command_line_limit`.

## 2. Lokalnie

### Sprzęt i narzędzia

- Kontener Linux (jądro 6.18.44), 4 rdzenie Intel Xeon @ 2.10 GHz, 15 GB RAM.
- `rustc 1.97.0 (2d8144b78 2026-07-07)`, `cargo 1.97.0`.
- Osobny katalog `target` w worktree, zależności pobrane wcześniej.

### Build (`39790ca`, ten sam kod produkcyjny co w `908c991`)

| Polecenie | Wynik | Czas |
|---|---|---|
| `cargo build --workspace` | OK | 7,8 s |
| `cargo build --workspace --release` | OK | 9,4 s |

### `rulesmith --version`

Te same wyniki w `target/debug/rulesmith` i `target/release/rulesmith`, na obu commitach:

| Polecenie | stdout | Kod wyjścia |
|---|---|---|
| `rulesmith --version` | `rulesmith 0.1.0` | 0 |
| `rulesmith -V` | `rulesmith 0.1.0` | 0 |
| `rulesmith --version --json` | koperta niżej | 0 |

```json
{"schema":1,"tool":"rulesmith","version":"0.1.0","command":"version","status":"ok","exit_code":0,"result":{"name":"rulesmith","version":"0.1.0"},"diagnostics":[]}
```

Koperta ma klucze `schema`, `tool`, `version`, `command`, `status`, `exit_code`, `result` i `diagnostics`. Wersja zgadza się z `[workspace.package] version = "0.1.0"`.

### `rulesmith --help`

Kod 0. Pomoc wymienia 10 poleceń z PRD w kolejności z US-004: `init`, `translate`, `check`, `explain`, `fuzz`, `sim`, `goals`, `report`, `replay`, `run`. Każde jest oznaczone `(planned)`, a na końcu listy jest `help`. Opcje globalne: `--json`, `-q/--quiet`, `-v/--verbose`, `--color <WHEN>`, `-h/--help`, `-V/--version`.

Niezaimplementowane polecenie (`rulesmith fuzz`) kończy się kodem 69. Na stderr pojawia się `error[E0003]: \`rulesmith fuzz\` is not implemented yet` z notą `planned for milestone M3a`. Z `--json` wynikiem jest koperta ze `status: "not_implemented"`, `exit_code: 69` i diagnostyką `E0003`.

### Bramka (`docs/process.md`) i `cargo metadata --locked`

| Polecenie | `39790ca` | `908c991` |
|---|---|---|
| `cargo metadata --locked --format-version 1` | OK, 0,1 s | OK |
| `cargo fmt --all -- --check` | OK, 0,2 s | OK |
| `cargo clippy --workspace --all-targets -- -D warnings` | OK, 0 ostrzeżeń, 4,2 s | OK, 0 ostrzeżeń |
| `cargo test --workspace` | OK, 236 passed, 0 failed, 0 ignored, 1 min 17 s | OK, 237 passed, 0 failed, 0 ignored, 44 s |
| `cargo build -p rs-dsl -p rs-engine -p rs-bots --target wasm32-unknown-unknown` | OK | OK |
| `python3 -I tests/ci/check_workflow.py` (dodatkowo) | OK, 0 failures | — |

Na `908c991` przybył jeden test: `us004_windows_argument_sizes_fit_the_command_line_limit`. Lokalny podział testów na binarki jest taki sam jak w kolumnie Linux w tabeli przebiegu #6. Najdłużej trwa `us002_acceptance` (40–80 s zależnie od maszyny), bo buduje workspace'y robocze.

## 3. Stories M0

Wynik dla `908c991`, przebieg #6.

| Story | Kryteria | Testy w repo | Wynik |
|---|---|---|---|
| US-001 Workspace z granicami modułów | 9 crate'ów; katalogi `games/`, `reference/`, `docs/`; `forbid(unsafe_code)` w rdzeniu | `crates/rs-cli/tests/us001_acceptance.rs`, `workspace_layout.rs` | PASS na 3 systemach |
| US-002 Test granic modułów | test na `cargo metadata` odrzuca zależność rdzenia od `rs-cli`, `rs-report`, `rs-translate` i `rs-sim`; jawna lista zależności zewnętrznych | `module_boundaries.rs`, `core_lints.rs`, `us002_acceptance.rs` | PASS na 3 systemach |
| US-003 CI na trzech systemach i WASM | macierz Linux, macOS, Windows; kroki test, clippy, fmt; osobny krok WASM | `us003_ci.rs`, `us003_ci_blackbox.rs`, `tests/ci/check_workflow.py` | PASS: testy i samo CI zielone na 3 systemach |
| US-004 Pusty CLI | `--version`; `--help` z 10 poleceniami; niezaimplementowane polecenie daje komunikat i kod niezerowy | `us004_cli.rs`, `us004_blackbox.rs` | PASS na 3 systemach (w #4 FAIL na Windows) |
| US-005 CLAUDE.md i zasady pracy agentów | treść `CLAUDE.md`; szablon PR z polami story, wymagania, kryteria | `us005_claude_md.rs`, `us005_acceptance.rs`, `tests/ci/run_claude_md_commands.py` | PASS na 3 systemach |

Każde kryterium stories M0 jest pokryte testami w repo.

## Znalezione błędy

### 1. `us004_long_and_many_arguments` przekraczał limit linii poleceń Windows (naprawione)

- **Gdzie:** `crates/rs-cli/tests/us004_blackbox.rs`, test testera z US-004 (commit `5c2d773`).
- **Kroki:** `cargo test -p rs-cli --test us004_blackbox us004_long_and_many_arguments` na Windows (job [141316999416](https://github.com/lukaszgajownik-og/super-image/actions/runs/46253556631/job/141316999416)).
- **Oczekiwane:** test zielony na 3 systemach.
- **Faktyczne:** panika `failed to start rulesmith: Os { code: 206, kind: InvalidFilename, message: "The filename or extension is too long." }`.
  - Test podawał argument ze 100 000 znaków, a w ostatnim przypadku 20 000 argumentów, razem około 190 000 znaków.
  - `CreateProcessW` przyjmuje linię poleceń do 32 767 jednostek UTF-16, więc system nie uruchamiał `rulesmith`.
  - Kod produkcyjny nie był winny.
- **Poprawka:** `f4dbdf3` („US-004: keep long-argument test within the Windows command-line limit”), zmergowana do `m0-skeleton` w `a1e00d1`.
  - Na Windows test używa argumentu 30 000 znaków i 2 000 krótkich argumentów. Przed uruchomieniem procesu sprawdza, czy każda linia poleceń mieści się w limicie.
  - Na Linuksie i macOS rozmiary zostały bez zmian.
  - Nowy test `us004_windows_argument_sizes_fit_the_command_line_limit` na każdym systemie sprawdza, czy rozmiary dla Windows mieszczą się w limicie z zapasem 512 znaków na ścieżkę programu.
- **Weryfikacja:** przebieg #6 jest zielony na Windows. Binarki, które w #4 się nie uruchomiły, przeszły na Windows bez zmian.

W przebiegu #6 nie ma nowych błędów.
