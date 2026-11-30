# CLAUDE.md

Przewodnik dla sesji agentów pracujących nad Rulesmith: narzędziem w Ruście do projektowania i testowania logiki planszówek. Zbiera polecenia i konwencje, które nie wynikają wprost z kodu. Nie powtarza dokumentów, tylko do nich odsyła:

- [PRD.md](PRD.md): wymagania z identyfikatorami (T-, D-, E-, F-, B-, S-, G-, R-, N-) i decyzje.
- [docs/user-stories.md](docs/user-stories.md): stories, kryteria akceptacji, zależności.
- [docs/roadmap.md](docs/roadmap.md): etapy i kamienie milowe z kryteriami.
- [docs/process.md](docs/process.md): role, pętla pracy story, gałęzie, bramka jakości.
- [.claude/agents/](.claude/agents/): definicje ról (implementer, reviewer, tester, ux-designer, reporter).
- [docs/ux/](docs/ux/): briefy UX, kontrakt wyjścia CLI i składni.
- [docs/dsl-spec.md](docs/dsl-spec.md): specyfikacja DSL v0, jedyny kontrakt DSL między agentami. Pełne przykłady: `games/nim/nim.rsm`, `games/war/war.rsm`.

## Bramka jakości

```
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo build -p rs-dsl -p rs-engine -p rs-bots --target wasm32-unknown-unknown
```

Blok jest identyczny z bramką w [docs/process.md](docs/process.md) i z krokami [.github/workflows/ci.yml](.github/workflows/ci.yml). Pilnują tego testy (`crates/rs-cli/tests/us003_ci.rs`, `us005_claude_md.rs` i `tests/ci/check_workflow.py`), więc zmiana bramki to w jednej gałęzi: `docs/process.md`, `ci.yml`, ten plik i [szablon PR](.github/pull_request_template.md).

CI uruchamia dodatkowo:

```
cargo metadata --locked --format-version 1 > /dev/null
```

Sprawdza, że `Cargo.lock` jest aktualny. Po każdej zmianie zależności lub wersji commituj `Cargo.lock` razem z manifestem. Wersje w `[workspace.dependencies]` to zakresy `^` (nie `=x.y.z`): dokładne wersje przypina `Cargo.lock`, a CI pilnuje go przez `--locked`.

Lokalny odpowiednik całego CI (wymaga Pythona 3.8+ i PyYAML):

```
python3 -I tests/ci/check_workflow.py --run
```

Bez `--run` sprawdza tylko strukturę workflow. Z `--run` wykonuje każdy krok `run:` z repo tak jak GitHub (`bash -eo pipefail`).

Pojedynczy plik testów: `cargo test -p rs-cli --test us002_acceptance`. Testy w `crates/rs-cli/tests/` uruchamiają zagnieżdżone `cargo` i są wolniejsze od reszty.

### Toolchain

[rust-toolchain.toml](rust-toolchain.toml) przypina dokładną wersję Rusta (`channel`) z rustfmt, clippy i targetem `wasm32-unknown-unknown`. Podbicie wersji wymaga w tym samym commicie zmiany `channel` i `rust-version` w `[workspace.package]` w [Cargo.toml](Cargo.toml) (test `workspace_rust_version_matches_the_pinned_toolchain`). Każdy crate dziedziczy `rust-version.workspace = true` i `[lints] workspace = true`.

## Struktura repo

| Ścieżka | Co zawiera |
|---|---|
| `crates/rs-dsl` | rdzeń: parser, AST, walidacja, formatter |
| `crates/rs-engine` | rdzeń: stan, akcje, interpreter zasad |
| `crates/rs-bots` | rdzeń: boty losowy, zachłanny, MCTS |
| `crates/rs-sim` | równoległy symulator, metryki |
| `crates/rs-fuzz` | niezmienniki, generatory, minimalizacja |
| `crates/rs-goals` | asercje na metrykach |
| `crates/rs-report` | raport HTML i JSON |
| `crates/rs-translate` | klient modelu, prompty, eval |
| `crates/rs-cli` | polecenie `rulesmith`; w `tests/` testy struktury całego workspace |
| `games/` | korpus gier w DSL (`nim/`, `war/`, `ticket-to-ride/`) |
| `reference/` | ręczne implementacje wzorcowe do testu różnicowego, patrz niżej |
| `docs/` | dokumentacja projektu, briefy UX, raporty kamieni |
| `tests/ci/` | sprawdzenie workflow CI spoza workspace Cargo |

## Granice modułów (N-3, N-4)

- Rdzeń to `rs-dsl`, `rs-engine`, `rs-bots`, w warstwach `rs-dsl` < `rs-engine` < `rs-bots`. Crate rdzenia może zależeć tylko od niższych crate'ów rdzenia i od zewnętrznych crate'ów z listy dozwolonych. Rdzeń nigdy nie zależy od `rs-cli`, `rs-report`, `rs-translate`, `rs-sim`.
- Jedyne źródło tych zasad to `[workspace.metadata.rulesmith]` w [Cargo.toml](Cargo.toml): `core`, `non-core`, `forbidden-for-core`, `core-allowed-external`. Każdy członek workspace jest dokładnie na jednej z list `core` i `non-core`. Sprawdzają to `crates/rs-cli/tests/module_boundaries.rs` i `us002_acceptance.rs`.
- Zewnętrzna zależność rdzenia (normalna albo build, także przechodnia i proc-macro) wymaga w tej samej zmianie wpisu `nazwa = "po co rdzeń jej potrzebuje"` w `[workspace.metadata.rulesmith.core-allowed-external]`, osobno dla każdego crate'a w drzewie (`cargo tree -p rs-engine -e normal,build`). Dev-dependencies rdzenia nie są ograniczone.
- Nowy crate rdzenia: wpis w `core`, atrybuty lintów skopiowane z `lib.rs` istniejącego crate'a rdzenia, kopia jego `clippy.toml` i dopisanie do polecenia WASM w bramce.

## Rdzeń: zakazy i linty

- `lib.rs` każdego crate'a rdzenia ma `#![forbid(unsafe_code)]`, poza `cfg(test)` `deny` dla `unwrap_used`, `expect_used`, `panic`, `indexing_slicing`, `string_slice`, `unreachable` (N-8), `arithmetic_side_effects` (D-4, specyfikacja 8.2: wartości zasad wyłącznie przez `checked_*` z błędem reguły, bez zawijania i nasycania; `saturating_*` tylko dla wartości technicznych, np. kolumn i liczników parsera) i `forbid` dla `disallowed_methods`, `disallowed_types`, `disallowed_macros` (N-3). Komplet sprawdza `crates/rs-cli/tests/core_lints.rs`.
- Zakazy N-3 (pliki, ścieżki, sieć, wątki, procesy, zegar, zmienne środowiska, stdio, `println!`, `thread_local!`) są w `crates/{rs-dsl,rs-engine,rs-bots}/clippy.toml`. To trzy identyczne bajt w bajt kopie, test pilnuje zgodności: zmieniaj wszystkie naraz. `allow-invalid = true` tylko przy ścieżkach `std::os::<platforma>`. Część testów zakazów działa tylko na Windows, czyli tylko w CI.
- `forbid` znaczy, że lokalne `#[allow]` w kodzie produkcyjnym nie zadziała. Wejście i wyjście robi host (`rs-cli`, `rs-sim`, później front-end webowy) i przekazuje rdzeniowi dane.
- Budżet czasu (np. MCTS) podaje host: mierzy czas sam i przestaje wołać rdzeń albo przekazuje budżet iteracji. Rdzeń nie czyta zegara. Nie luzuj tego zakazu.
- Testy integracyjne w `crates/<rdzeń>/tests/` to osobne crate'y: `forbid` z `lib.rs` ich nie obejmuje, ale `clippy.toml` tak, więc `-D warnings` odrzuca np. `std::fs`. Fixture'y z katalogu crate'a (np. `crates/rs-engine/tests/data/`) czytaj przez `include_str!`. Plików spoza crate'a (`games/`, `docs/`, `tests/spec/`) nie wczytuj przez `include_str!`, bo scratch workspace w testach rs-cli kopiuje tylko `crates/` i taki test by się tam nie skompilował: czytaj je w czasie działania (`fs::read_to_string` od `CARGO_MANIFEST_DIR`) z lokalnym `#[allow(clippy::disallowed_methods, clippy::disallowed_types, reason = "...")]`, jak `crates/rs-engine/tests/common/mod.rs`.
- Determinizm (N-1): żadna iteracja po `HashMap`/`HashSet` nie wpływa na wynik (używaj `BTreeMap`, `IndexMap` albo sortuj), żadnych `f32`/`f64` w zasadach i stanie, losowość tylko z jawnego ziarna.
- Odporność (N-8): w kodzie produkcyjnym rdzenia `get()` i `?` zamiast indeksowania i `unwrap`. Błąd ma typ, stały kod i kontekst.

## Konwencje

- Commit: `US-xxx: short description in English`, w treści `Refs:` z identyfikatorami wymagań z PRD:

  ```
  US-107: seeded RNG in the engine state

  Refs: E-2, N-1
  ```

- Test: identyfikator story i wymagań w nazwie albo w komentarzu nad testem, np. `// US-107 E-2 N-1`. Każde kryterium akceptacji ma co najmniej jeden test.
- Język (decyzja 4 w PRD): kod, komentarze, komunikaty CLI, commity i raport narzędzia po angielsku, dokumentacja projektu w `docs/` po polsku.
- Zmiana DSL: w tej samej gałęzi zmiana `docs/dsl-spec.md`, przykład w `games/` i test. Pliki zasad mają rozszerzenie `.rsm`, pierwsza linia niebędąca komentarzem to nagłówek `dsl 0` (D-9, [brief US-101](docs/ux/US-101.md)).
- Końce linii LF wszędzie: wymusza je [.gitattributes](.gitattributes) (`* text=auto eol=lf`), test sprawdza pliki `.rs`, `.toml` i `ci.yml`.

## Gałęzie i zasady pracy

- Jeden kamień milowy to jedna gałąź i jeden zestaw kryteriów (`m0-skeleton`, `m1-dsl-engine`, ...). Agent kończy, gdy kryteria przechodzą w CI. Pełna tabela gałęzi jest w [docs/process.md](docs/process.md).
- Gałąź story `us-xxx` zakładasz od gałęzi kamienia i commitujesz tylko na niej. Gałęzie stories są lokalne: nie pushuj, merge (`--no-ff`) robi orkiestrator.
- Jedna sesja to jedna story. Nie implementuj stories, które od niej zależą. Gdy brakuje czegoś z zależności, zgłoś to zamiast obchodzić.
- Zakaz zmian w `reference/` bez zgody człowieka. W planie pisze tam tylko implementer US-202.
- Separacja silnika i implementacji referencyjnej: sesja US-202 nie czyta `crates/rs-engine`, `crates/rs-dsl` ani `games/ticket-to-ride`, a pozostałe sesje nie czytają `reference/` (szczegóły w `.claude/agents/implementer.md`). Wspólny kontrakt to `docs/dsl-spec.md` i publiczne API z US-106.
- PR opisuje [szablon](.github/pull_request_template.md): story, wymagania, kryteria akceptacji z testami, bramka, odstępstwa.

## CLI

- Kontrakt CLI jest w [docs/ux/US-004.md](docs/ux/US-004.md): stdout to wynik, stderr to diagnostyki; kody wyjścia 0 `ok`, 1 `failed`, 2 `usage`, 3 `invalid`, 4 `inconclusive`, 5 `io`, 69 `not_implemented`, 70 `internal`, 130 `interrupted`; diagnostyki w formacie rustc ze stałymi kodami (`E0001`-`E0999` CLI, `E1xxx` parser, `E2xxx` walidacja, ...); `--json` wypisuje na stdout dokładnie jeden dokument JSON.
- Nowe polecenie, flaga albo kod błędu: najpierw sprawdź brief (zarezerwowane nazwy flag, zakresy kodów). Sekcje oznaczone tam `[kontrakt]` można rozszerzać, nie zmieniać.

## Testy struktury workspace

- Testy granic, lintów, CI i tego pliku są w `crates/rs-cli/tests/`, bo `rs-cli` nie jest rdzeniem i może używać plików i procesów. Wspólne helpery są w `crates/rs-cli/tests/common/mod.rs` (`repo_root`, `cargo`, `metadata`, `boundaries`, `scratch_workspace`).
- Testy, które celowo coś psują, robią to na kopii w katalogu tymczasowym, np. `CARGO_TARGET_TMPDIR` (`scratch_workspace` kopiuje `Cargo.toml`, `Cargo.lock`, `rust-toolchain.toml` i wybrane crate'y), nigdy na repo.
- Zagnieżdżone `cargo` uruchamiaj przez `common::cargo()` (czyści `CARGO_TARGET_DIR`, `RUSTFLAGS` i podobne) z `--offline` na kopii `Cargo.lock`. Zależność dodana w kopii musi już być w `Cargo.lock`, inaczej test nie przejdzie bez sieci.
