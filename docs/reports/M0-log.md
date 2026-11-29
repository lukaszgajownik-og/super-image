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
