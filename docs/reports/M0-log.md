# Dziennik M0

Wpisy dopisuje orkiestrator przy każdym merge'u story. Źródło dla raportu Reportera.

## US-001 Workspace z granicami modułów

- Commity: `2533907` (implementacja), `f36b04e` (testy akceptacyjne testera).
- Review: APPROVE w pierwszej rundzie, 0 blocker, 0 major, 5 minor.
- Testy: PASS, 16 testów akceptacyjnych testera i 4 testy implementera. Tester sprawdził też, że testy łapią celowo wprowadzone usterki (forbid → deny, usunięcie lintu, niedozwolona zależność).
- UX: nie dotyczy.
- Rundy poprawek: 0.
- Niezałatwione uwagi minor, przekazane dalej:
  - `rust-toolchain.toml` nie przypina wersji (`stable`), ryzyko czerwonego CI po nowym wydaniu Rusta → US-003.
  - Brak `rust-version` w `[workspace.package]` → US-003.
  - Linty rdzenia nie łapią `string_slice` ani przepełnień arytmetycznych (`arithmetic_side_effects`) → US-002 (`string_slice`), decyzja o arytmetyce → US-102/US-106.
  - Linty rdzenia są atrybutami w `lib.rs`, nowy crate rdzenia może je pominąć → US-002.
  - Test implementera porównuje dosłowny tekst `members = ["crates/*"]` → US-002 (sprawdzenie przez `cargo metadata`).
  - README mówi „przed M0” → aktualizacja przy zamknięciu M0.

## US-003 CI na trzech systemach i WASM

- Commity: `416c120` (implementacja), `0ff47af` (testy akceptacyjne testera).
- Review: APPROVE w pierwszej rundzie, 0 blocker, 0 major, 4 minor.
- Testy: PASS, 15 testów implementera i 10 testów testera oraz skrypt `tests/ci/check_workflow.py` (PyYAML, uruchamia kroki workflow lokalnie). Tester sprawdził, że testy łapią celowe usterki (brak `eol=lf`, rozbieżny `rust-version`).
- UX: nie dotyczy.
- Rundy poprawek: 0.
- Załatwione uwagi z US-001: przypięty toolchain 1.97.0, `rust-version` dziedziczone przez wszystkie crate'y.
- Decyzja orkiestratora: `cancel-in-progress: true` zostaje. Pośredni commit wypchnięty razem z nowszym może nie mieć własnego przebiegu CI, ale każdy stan gałęzi kamienia po merge'u ma.
- Niezałatwione uwagi minor:
  - Testy tekstowe workflow są kruche: dosłowne `rustup toolchain install ||`, `branches: ["**"]`, liczenie `timeout-minutes` także na poziomie kroków, tautologiczna pętla w teście WASM (`us003_ci.rs`).
  - Krok WASM nie wykrywa użycia `std::fs`/`std::thread` (kompilują się na wasm32); pilnuje tego US-002.
  - `actionlint` niedostępny lokalnie; brak sprawdzenia wyrażeń `${{ }}`.
