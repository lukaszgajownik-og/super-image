# Uwagi przekazane do kolejnych stories

Prowadzi orkiestrator. Przy starcie story wszystkie punkty z jej sekcji trafiają do polecenia dla Implementera, a po merge'u są stąd usuwane.

## US-102 Parser i AST

- Specyfikacja (§ Arytmetyka) wymaga kontrolowanej arytmetyki i64 bez zawijania: włączyć `clippy::arithmetic_side_effects` w crate'ach rdzenia (decyzja odłożona z review US-001).
- Literały całkowite ograniczone do 2^53−1, schemat AST w `crates/rs-dsl/schema/ast.schema.json`.
- Nowe kody z rundy poprawek US-101: E1037 (nazwa dłuższa niż 64 znaki), E2039 (`deal` ze strefy docelowej). Kształt trivia (`property_trivia`, `section_trivia`, `header_comments`, `header_trailing_comment`, `end_comments`) to kontrakt dla JSON Schema i formattera (US-103: `format(parse(x)) == x` bajt w bajt).
- Obiekty krawędzi `{"name","a","b"}` w §13.3 nie mają pól trivia ani dyskryminatora `node`, choć §4.2 liczy `edge_item` jako deklarację; rozstrzygnąć przy parserze albo w US-201 razem z tabelą krawędzi.
- Narzędzia testera w `tests/spec/` (Python) pilnują spójności specyfikacji, gramatyki i wektorów RNG aż do powstania parsera; parser z US-102 powinien przejść te same przypadki z `tests/spec/spec_cases.py`.

## US-104 Walidacja i diagnostyki

- Z US-102: parser zwraca tylko pierwszy błąd (`Result<Program, Diagnostic>`), bez odtwarzania po błędzie — brief US-104 zakłada kilka błędów naraz tylko z walidacji (walidacja rusza, gdy parser nie zgłosił błędu), więc to wystarcza; sprawdzić przy implementacji.
- Z US-102: nazwy na listach (`choose:`, `rank_by:`, wartości enumów) są w AST stringami bez spanów; E2004/E2025/E2006 wskażą cały węzeł, chyba że specyfikacja rozszerzy AST o spany nazw.
- Z US-102: główny wątek na Windows ma 1 MiB stosu, a build debug mieści limit głębokości 64 dopiero w 2 MiB — CLI parsuje w wątku z większym stosem (np. 8 MiB).

Uwagi z review i odbioru UX US-004, do zrobienia zanim powstanie pierwsze prawdziwe polecenie:
- Jedno źródło prawdy o flagach globalnych i ich arności (dziś powielone w `normalize`, `command_index`, `prescan`, `stub_global_flags`, `GLOBAL_OPTIONS` i definicji clap). `prescan` nie konsumuje wartości zaczynającej się od `-` (`--color --json fuzz` ma dać kopertę JSON z E0006).
- Rejestr poleceń: zamiast `implemented: bool` pola `args` i `run: Option<fn(&Context, &ArgMatches) -> Outcome>`; handler dostaje kontekst z opcjami globalnymi i środowiskiem.
- Błąd parsowania niesie `ExitStatus` jawnie (dziś wnioskowany z `diagnostic.code == INTERNAL`).
- `emit` poza `catch_unwind` (jeden dokument JSON nawet przy panice podczas renderu).
- E0008 bez dosłownego tekstu clapa; logika `owner` jak w E0002; `--json=...` w `stub_global_flags`.
- Sugestie bez względu na wielkość liter (`FUZZ` → `fuzz`).
- `--version` nie pojawia się w `global_options` na poziomie polecenia.
- Sekcja „Do poprawy przy US-104” w `docs/ux/US-004.md`.

## US-503 Pętla poprawek tłumacza

- Rozważyć pole `applicability` (`certain`/`likely`) w `suggestion`, żeby pętla T-3 mogła sama stosować „did you mean” (odłożone z briefu US-104).

## US-106 Silnik

- Obserwator wykonania (hook na instrukcje, `require`, porównania w niezmiennikach) przyda się `replay -v` (US-108), fuzzerowi i raportowi; rozważyć w API silnika.

## US-107 Determinizm

- Hash stanu: 64 bity, nie obejmuje zasad (brief US-108; dzięki temu powtórka pokazuje, od której tury zmiana zasad ma znaczenie).

- Kryterium M1 wymaga hasha identycznego natywnie i w WASM: dodać do CI krok, który uruchamia testy rdzenia w WASM (np. `wasm32-wasip1` z runtime albo `wasm-bindgen-test`/`wasmtime`), a nie tylko buduje (uwaga z raportu M0). Uwaga na N-3: runtime WASM i harness testów żyją poza crate'ami rdzenia.

- Zakazać `HashMap`/`HashSet`/`RandomState` w rdzeniu (clippy.toml) albo wymusić deterministyczny hasher: domyślny hasher bierze entropię z systemu.

## Integracja US-104 + US-106

- Silnik (US-106) ma własny ewaluator wyrażeń stałych (`const_value` w `instance.rs`, `floor_div`/`floor_mod` w `exec.rs`), a spec §14 (US-104) mówi, że walidator i silnik współdzielą `rs_dsl::consteval`. Po merge'u obu: silnik przechodzi na `consteval` (semantyka dziś identyczna — sprawdził reviewer US-104).

## US-110 Tanie kopiowanie stanu

- Z review US-106: każda instrukcja prymitywna alokuje `Vec<bool>` długości liczby instancji wyzwalaczy i przegląda wszystkie (O(instrukcje × instancje)) — indeks wyzwalaczy po obserwowanej strefie. Każdy kandydat z kosztem klonuje cały `Core` (setki kandydatów `claim_route` w TtR) — dziennik cofania zamiast klonu. `legal_actions` alokuje `String` nazw dla każdej akcji.

## US-111 Błędy bez paniki

- Ujednolicić `rs_engine::ErrorCode` z `rs_dsl::Code` (silnik używa niektórych E2xxx szerzej niż §15.2, np. E2014 dla pustego enum, E2002 dla nieznanej widoczności).

## US-201 / US-202 Wsiąść do Pociągu

- Z US-202 (implementacja referencyjna, w weryfikacji): parametr liczby dobieranych kart — referencja przyjęła nazwę `cards_per_draw`, zakres 1..5, domyślnie 2; odkryta lokomotywa tylko jako pierwsza karta i kończy turę; każda kolejna karta podlega zasadom drugiej, `second_draw` trwa, dopóki gracz nie dobrał tylu kart, ile parametr, i `can_draw_second()` jest spełnione. US-201 zapisuje tak samo (albo kontrakt zostaje doprecyzowany przed US-203).
- Kontrakt §3.1: liczba „4459 kroków decyzyjnych” dla partii z §5.2 nie zgadza się z sumą akcji z tabeli (2584) — do poprawy w kontrakcie.
- US-203 nie porównuje kodów błędów dla akcji gracza niebędącego bieżącym ani szczegółów odczytu źle zbudowanego JSON akcji (§12.1) — tam implementacje mogą się różnić; porównuje listy legalnych akcji, migawki §3.12 i wynik.
- Po końcu partii bieżący gracz i krok są przesunięte (§3.6, §16.7) — silnik musi robić tak samo, inaczej migawka po ostatniej akcji się rozjedzie.

- US-203: linie `expect` z wartościami liczników w powtórkach z rozbieżności (odłożone z briefu US-108).
- US-202 nie czyta `tests/spec/ttr_contract/` (skrypty, którymi policzono wektory kontrolne), `crates/rs-engine`, `crates/rs-dsl`, `games/ticket-to-ride`.

- Przed startem US-202 orkiestrator przygotowuje wspólny opis zasad (bez kodu i bez DSL): lista komponentów w kolejności id, kolejność setupu, nazwy, kolejność i dziedziny parametrów akcji (§16 specyfikacji). Bez tego implementacja referencyjna nie odtworzy tasowania ani kolejności legalnych akcji.
- Plansze (`graph`, `grid`), wzorce komponentów, lokomotywy, „brak właściciela” do rozstrzygnięcia w US-201.
- Wyzwalacz odpalający drugi raz w tej samej jednostce wykonania jest pomijany; ocenić przy przetasowaniu przy dobieraniu wielu kart.
- Prognoza Designera UX z odbioru US-101 (rozwiązać w DSL przed lub w US-201):
  1. Tura z wyborem jednej z trzech opcji i dobieraniem dwóch kart: potrzebne pomijanie kroków albo kroki warunkowe (inaczej wymuszony `pass` zawyża metrykę ruchów wymuszonych).
  2. Nierówna liczba kopii (12 kart na kolor, 14 lokomotyw): lokomotywa jako osobny rodzaj wymaga wzorców komponentów, inaczej `move N from hand` to E2015.
  3. Komponenty należące do gracza (45 wagonów na gracza): brak `per player` dla tokenów i pól typu `player`.
  4. Wybór biletów („zachowaj 1–3 z 3”): parametr-podzbiór albo sekwencja akcji.
  5. Nazwy predeklarowane `draw` i `owner` kolidują ze słownictwem gry; E2006 ma wyjaśniać nazwę predeklarowaną i proponować np. `draw_cards`, `claimed_by`.
  6. Uzupełnianie rynku i reguła trzech lokomotyw: brak nazwanych bloków instrukcji, więc ten sam blok byłby kopiowany do każdej akcji dobierania.
  7. Krawędzie planszy: zamiast listy `edge nazwa: a, b` tabela z atrybutami (kolor, długość, podwójność), jeden zapis tej samej rzeczy.
  8. Ukryte liczniki (punkty z biletów) vs domyślnie publiczne liczniki: decyzja świadoma, bez domyślnej widoczności.

## US-301+ / US-401+ Fuzzer i symulator

- `sim --save-replays` (US-401/US-402) zapisuje powtórki w formacie `.replay` z briefu US-108. Propozycja z briefu US-108: polecenie z wynikiem przy kodzie 1 wypisuje go na stdout z `failed:` — stosować w `fuzz`, `sim`, `goals`.

- Hook paniki w rs-cli jest globalny i zawsze robi `Backtrace::force_capture()`: przy łapaniu paniki partii przez `catch_unwind` przechwytywać backtrace tylko z `--verbose`, paniki z innych wątków przekazywać do poprzedniego hooka.

## US-409 Cele

- Słownik metryk w `goals` w specyfikacji jest tymczasowy (`median`, `win_rate`, `skill_share`); zmiana nazw wymaga zmiany plików gier.

## Zamknięcie M0

- README: zaktualizować „Stan: przed M0”.
- Polityka wersji zależności: `=x.y.z` w `[workspace.dependencies]` (US-004) vs zakresy `^` z `Cargo.lock` i `--locked` w CI. Decyzja orkiestratora: przejść na `^` przy pierwszej story, która dodaje zależność do workspace, i opisać w CLAUDE.md.

## US-207 / US-208 Rozszerzenia DSL

- Numeracja: US-207 (zmergowane) ma E1039–E1041; przy merge'u US-102 dopisać wiersz E1038 w tabeli §15.1 i rozwiązać konflikty w `docs/dsl-spec.md` i `tests/spec/`.
- US-208: implementuje konstrukcje z US-207 (§7.4–7.15, §8.5–8.7, §9.8–9.9, §10.10, §13.4); odświeżyć złote AST i schemat z US-102; szkic `games/rail-sketch/rail_sketch.rsm` jako plik testowy; narzędzia testera `tests/spec/rsm_exec.py`, `ttr_hand.py`, `check_us207.py` są niezależną wyrocznią.
- Fixture `crates/rs-dsl/tests/data/spec_corpus.json` trzeba wygenerować ponownie po zmianie specyfikacji lub `tests/spec`: `python3 -I crates/rs-dsl/tests/spec_corpus.py > crates/rs-dsl/tests/data/spec_corpus.json`.
