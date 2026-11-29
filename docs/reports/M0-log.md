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

## US-002 Test granic modułów

- Commity: `20f45d2` (implementacja), `155adf9` (testy akceptacyjne testera), `cc30128` (runda poprawek).
- Review: CHANGES w pierwszej rundzie (1 major: `add_dependency` nieodporne na CRLF w CI na Windows; 2 minor), po poprawkach POTWIERDZENIE: ROZWIĄZANE.
- Testy: FAIL w pierwszej rundzie, 15 testów testera, 3 czerwone. Tester sprawdził 34 sposoby obejścia zakazów; trzy luki:
  1. zależność rdzenia od `rs-cli` znikała z `resolve`, bo rs-cli nie miał targetu lib;
  2. przestarzałe API (`std::fs::soft_link`, `std::thread::sleep_ms`, `park_timeout_ms`) omijało zakazy;
  3. `std::os::unix` (pliki, gniazda, procesy) i `std::os::windows::fs` nie były zakazane.
  Po poprawkach wszystkie testy testera przechodzą bez zmian w ich pliku.
- UX: nie dotyczy.
- Rundy poprawek: 1.
- Załatwione uwagi z US-001: `clippy::string_slice`, test kompletu lintów w każdym crate'cie rdzenia, członkowie workspace przez `cargo metadata`.
- Decyzje implementera przyjęte przez orkiestratora: zakazy N-3 szersze niż w zadaniu (Path, env, stdio, print-makra, thread_local, exit/abort), poziom `forbid` poza `cfg(test)`, zasada warstw rdzenia (dsl < engine < bots), konfiguracja w `[workspace.metadata.rulesmith]`.
- Ryzyko: test `core_crates_reject_windows_specific_file_functions` działa tylko na Windows, pierwszy raz w CI po tym merge'u.
- Przekazane dalej:
  - US-005 (CLAUDE.md): każda zewnętrzna zależność rdzenia, także przechodnia i proc-macro, wymaga wpisu w `core-allowed-external`; testy integracyjne crate'ów rdzenia czytają pliki przez `include_str!` albo z lokalnym `allow` z uzasadnieniem; budżet czasu podaje host, nie rdzeń.
  - US-107: zakazać `HashMap`/`RandomState` w rdzeniu albo wymusić deterministyczny hasher (ukryta losowość, N-1).
  - Poza zakresem, do decyzji później: `include_bytes!`/`include_str!`/`env!`/`build.rs` w rdzeniu; allowlista działa po nazwie i obejmuje zależności `cfg(any())`.

## US-005 CLAUDE.md i zasady pracy agentów

- Commity: `e048a00` (implementacja), `0917362` (testy akceptacyjne testera).
- Review: APPROVE w pierwszej rundzie, 0 blocker, 0 major, 4 minor.
- Testy: PASS, 12 testów implementera i 22 testy testera oraz skrypt `tests/ci/run_claude_md_commands.py`, który uruchamia każde polecenie z CLAUDE.md dosłownie (8/8, 1 min 13 s na 4 rdzeniach). Tester sprawdził eksperymentem, że reguły opisane w CLAUDE.md faktycznie działają (testy integracyjne rdzenia z `std::fs` i `println!` padają w clippy, `include_str!` i lokalny `allow` przechodzą). Mutacje CLAUDE.md i szablonu PR wykryte (7 testów).
- UX: nie dotyczy.
- Rundy poprawek: 0.
- Niezałatwione uwagi minor:
  - Lista miejsc z bramką w CLAUDE.md jest niepełna: stała `GATE` w `us003_ci.rs`, polecenie WASM w `.claude/agents/implementer.md` i `tester.md` (bez testu), `check_workflow.py` uruchamiany ręcznie, nie przez CI.
  - Zasady „gałąź `us-xxx`” i „jedna sesja to jedna story” opisują tylko implementera; inne role commitują na swoich gałęziach.
  - `games/nim`, `games/war`, `games/ticket-to-ride` opisane jak istniejące (test akceptuje je przez listę PLANNED; usunąć z listy, gdy powstaną).
  - Kody wyjścia w CLAUDE.md dublują brief US-004 (tester dodał test zgodności, więc rozjazd zostanie wykryty).
  - `python3 -I` pomija user site-packages: PyYAML musi być systemowy albo w venv.

## US-004 Pusty CLI

- Commity: `687fdb1` (implementacja), `5c2d773` (testy akceptacyjne testera), `a58cf9e` (runda poprawek); brief UX `33672d3`, aktualizacja briefu `8b1fd51`.
- Review: APPROVE w pierwszej rundzie, 0 blocker, 0 major, 8 minor (część zrobiona w rundzie poprawek: hook testowy paniki tylko w debug, jedno źródło prawdy o flagach globalnych, logika `owner` w E0008).
- UX: ACCEPT, 4 minor (brzmienie E0008, `--color --json`, sugestie bez wielkości liter, `--version` w `global_options` polecenia) — wszystkie zrobione w rundzie poprawek; brief zaktualizowany pod zaakceptowane odstępstwa (E0007, E0008, pierwszeństwo kodu 69, `milestone` zamiast `story`, `--quiet` nie wycisza pomocy i wersji).
- Testy: FAIL w pierwszej rundzie, 36 testów czarnej skrzynki testera, 6 czerwonych:
  1. [major] `--json` przepadało po `--color` bez wartości (prescan brał `--json` za wartość);
  2. [major] „did you mean” wskazywało najmniej podobne polecenie;
  3. nieudany zapis na stdout (`/dev/full`) kończył się kodem 0;
  4. E0008 przepuszczało tekst clapa i zastępowało E0004/E0001 (`--json=true`, nie-UTF-8).
  Dodatkowo: wstrzykiwanie znaków sterujących terminala w komunikatach. Po poprawkach wszystkie 36 testów przechodzi; w dwóch testach testera zmieniono po jednej rzeczy wymuszonej przez poprawki (tekst help E9001 ≤80 kolumn, `ignore` testów paniki w release).
- Rundy poprawek: 1.
- Nowe kody: E5001 (nie można zapisać wyniku na stdout, kod 5).
- Przekazane dalej (US-104): rejestr poleceń z `args`/`run`, `ExitStatus` jawnie w błędzie parsowania, `emit` poza `catch_unwind`, hook paniki per wątek (US-301/US-401), polityka `=x.y.z`, skaner flag rozszerzyć o flagi poleceń z wartością, podwójny wpis `serde_json` w `crates/rs-cli/Cargo.toml`.

## Kryterium kamienia M0

- Pierwsze sprawdzenie (CI #4, `39790ca`): FAIL. Na Windows padł `us004_long_and_many_arguments` — test podawał linię poleceń ~190 000 znaków, a Windows przyjmuje najwyżej 32 767 (`CreateProcessW`, błąd 206). Przez to na Windows nie uruchomiły się jeszcze binarki `us004_cli`, `us005_*`, `workspace_layout` i krok WASM. Błąd testu, nie kodu produkcyjnego.
- Poprawka testera: `f4dbdf3` (rozmiary zależne od systemu plus test, który na każdym systemie sprawdza, że rozmiary windowsowe mieszczą się w limicie).
- Wniosek procesowy: rola Testera dostała regułę o przenośności testów (lokalna bramka działa tylko na Linuksie).
- Drugie sprawdzenie (CI #6, `908c991`): PASS na trzech systemach; Linux 237, macOS 234, Windows 232 testów, 0 czerwonych i 0 pominiętych (różnice z testów `cfg` tylko dla wybranych systemów). Szczegóły w `M0-criterion.md`.
