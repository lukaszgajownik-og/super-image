# Dziennik M1

Wpisy dopisuje orkiestrator przy każdym merge'u story. Źródło dla raportu Reportera.

## US-101 Specyfikacja DSL v0

- Commity: `37e12e9`, `21aeeff` (implementacja), `3072946`, `979f223`, `811c7c6` (narzędzia testera), `3f8afd0`, `8edf32b` (runda poprawek); brief UX `246208f`.
- Produkt: `docs/dsl-spec.md` (19 sekcji), `games/nim/nim.rsm`, `games/war/war.rsm`, `crates/rs-dsl/tests/spec_files.rs`, narzędzia testera `tests/spec/` (Python, stdlib) i `crates/rs-dsl/tests/spec_tools.rs`.
- Review: CHANGES w pierwszej rundzie (1 blocker: strefa i akcja `battle` w Wojnie łamały §6.1; 3 major: sprzeczność §6.2 z §7.10/§7.11 dla kluczy `per`, `deal` niecałkowity i niejednoznaczny przy źródle będącym instancją strefy docelowej, brak trivia właściwości w AST; 8 minor). Po poprawkach POTWIERDZENIE: ROZWIĄZANE.
- Testy: FAIL w pierwszej rundzie, 39 sprawdzeń narzędzi testera (niezależny lekser, parser z EBNF wczytywanym dosłownie ze specyfikacji, RNG, dwa interpretery Wojny), 3 czerwone — te same problemy co review 1, 2, 4. 600 mutacji w CI (18 000 ręcznie) bez rozbieżności parsera z gramatyką. Wektory RNG zgodne z publicznymi wektorami referencyjnymi; wektory Wojny zgodne w trzech niezależnych implementacjach (implementer, reviewer, tester). Po poprawkach 39/39; tester potwierdził, że zmiany implementera w dwóch jego narzędziach są wierne nowej specyfikacji i niczego nie osłabiają (sprawdzone mutacjami).
- UX: CHANGES (1 major = blocker z review; 4 minor), po poprawkach ACCEPT.
- Rundy poprawek: 1.
- Odstępstwa przyjęte: specyfikacja po angielsku (część promptu tłumacza, T-10), `when:` w wyzwalaczach, `win_rate(seat: 1)`, `ordered: true` w strefie `battle`, liczniki tylko całkowite i publiczne w v0, osobna sekcja `board`, wzorce komponentów i lokomotywy przesunięte do US-201.
- Nowe kody: E1037, E2039.
- Przekazane dalej: `docs/handoff.md` (US-102, US-201/US-202, US-409) na gałęzi sesji.

## US-102 Parser i AST w JSON

- Commity: `e21d1f5`, `d2033ec`, `1e0a919`, `d4de48b` (implementacja), `37e7273`, `488f1d6` (testy testera), `cf7c743`, `dbb40a1` (runda poprawek), `882026f` (integracja z US-207).
- Produkt: ręcznie pisany lekser i parser zstępujący w `rs-dsl`, AST w JSON ze schematem `crates/rs-dsl/schema/ast.schema.json`, kody E1001–E1038 ze spanami w znakach Unicode, `MAX_DEPTH = 20` (E1038). Jedyna zależność zewnętrzna rdzenia: serde z derive (7 wpisów w `core-allowed-external`). Polityka wersji: zakresy `^` + `Cargo.lock` + `--locked`. `clippy::arithmetic_side_effects` zabronione w rdzeniu.
- Wybór biblioteki parsera: parser pisany ręcznie, bo biblioteki (chumsky, pest, lalrpop, nom) dają ogólne komunikaty „expected one of …”, gubią trivia potrzebne formatterowi i dokładają proc-macro do allowlisty rdzenia; ręczny parser daje celowany kod dla każdej pomyłki z §15.1 i pełną kontrolę nad stosem.
- Review: CHANGES (1 major: limit 64 przepełniał stos w debug na wątku 1 MiB — główny wątek Windows — plik dający E1038 kończył się abortem; 6 minor), po poprawkach POTWIERDZENIE: ROZWIĄZANE (pomiar reviewera: przypadek E1038 przechodzi nawet przy 256 KiB).
- Testy: FAIL w pierwszej rundzie (testy własnościowe proptest 40 000 przypadków, niezależny walidator jsonschema, spany na wielobajtowych znakach, BOM, CRLF, WASM w node bajt w bajt jak natywnie na 491 plikach, 3315 mutacji różnicowo z parserem Pythona): 4 błędy — stos (jak review), AST głębokich plików nie wracało z JSON (limit 128 serde_json), komentarz w ostatniej linii bez `\n` w złym miejscu AST, 44 przypadki z kodem błędu nierozstrzygniętym w specyfikacji. Po poprawkach wszystko zielone, `KNOWN_CODE_DIFFERENCES` puste; tester potwierdził uczciwość zmian w swoich testach.
- Rundy poprawek: 1.
- Pomiary: najgłębsza konstrukcja na 20 poziomach zużywa 339 KiB stosu w debug, JSON najwyżej 81 poziomów (limit 128). Nim 5 poziomów, Wojna 6, szkic US-207 najwyżej 11.
- Zmiany w specyfikacji: §3.3, §3.5 (rozstrzygnięcia kodów), §4.4 (liczenie poziomów), §13.1 (Depth, kontrakt czytnika JSON), §13.3 (krawędzie jako węzły z trivia).
- Przekazane dalej: `NEEDS_US208` w `spec_corpus.rs` (41 wejść ze składnią US-207, które rs-dsl dziś odrzuca) — do opróżnienia w US-208; parser zwraca tylko pierwszy błąd (US-104 ok, bo wiele błędów daje walidacja); nazwy na listach bez spanów (US-104).

## US-103 Formatter

- Commity: `062f8ae`, `8ff71cc` (implementacja), `17378fb`, `0de6ed3` (testy testera), `0dffdc3` (runda poprawek).
- Produkt: `rs_dsl::format`, `format_source`, `MAX_WIDTH = 100`; drzewo układu z regułami §3.10. Nim i Wojna były już kanoniczne i wracają bajt w bajt.
- Zmiany specyfikacji: wyrażeń się nie łamie (linia może mieć ponad 100 kolumn), puste `cost`/`effect`/`final` zostają (AST odróżnia `[]` od `null`), liczby od 1_000 grupowane `_`, element z trivia nie jest usuwany; `///` za kodem w tej samej linii to E1031 (§3.4), końcowe `\r` nie należy do tekstu komentarza (§3.1, §13.1), pusty `require` bez trivia nie liczy się jako pierwszy element dla `blank_line_before` (§13.1).
- Review: CHANGES (1 major: `///` za kodem — formatter z poprawnego pliku robił plik niepoprawny albo po cichu zmieniał `doc`; 1 minor). Potwierdzenie po poprawkach wykonał orkiestrator (worktree reviewera usunięty przy sprzątaniu dysku): testy `us103_*` i `us103_t_*` zielone, sonda z przypadkami reviewera daje E1031, komentarz z `\r` przechodzi round-trip.
- Testy: FAIL w pierwszej rundzie (generator testera tylko ze specyfikacji, 40 000 wygenerowanych i 40 000 zmutowanych plików): 3 klasy łamiące `parse(format(x)) == parse(x)` — `///` za kodem, komentarz kończący się `\r`, pusta linia po usuniętym pustym `require`. Po poprawkach wszystkie testy testera przechodzą bez zmian w nich.
- Rundy poprawek: 1.
- Przekazane dalej (US-208): buildery formattera dla konstrukcji US-207 (`when`/`repeat`/`otherwise`, wzorce `move`, `move_one`, `do`, argumenty i filtr comprehension, `faces`, tabele, krawędzie z polami — prymitywy układu już są), rozszerzenie generatorów `us103_props.rs` i `gen103.rs`.

## US-106 API maszyny stanów

- Commity: `2e4c283`, `15dc0d4`, `c2896bd` (implementacja), `408dcdb` (testy testera), `130c0fe`, `46c74a4`, `27a0073` (runda poprawek), merge `c54d708`.
- Produkt: `rs-engine` — kompilacja AST do IR (`Rules::compile`), `new_game`, `legal_actions` (kolejność kanoniczna §10.3), `apply`, `observation`, `is_terminal`, `outcome`, `check_invariants`, obserwator wykonania z fazami, generator §11 (strumień 0 dla zasad). Silnik nie zna żadnej gry (test). Zgodny z dwoma niezależnymi interpreterami Pythona na 5082 stanach, wszystkie wektory §11.5.
- Review: CHANGES (1 blocker: rekurencyjny łańcuch wyzwalaczy przepełniał stos — abort procesu przy kilku tysiącach poziomów; 2 major: równość `State` przez adres `Arc`, limity rozmiaru gry spoza specyfikacji zgłaszane kodami o innym znaczeniu; 8 minor). Potwierdzenie po poprawkach wykonał orkiestrator (worktree reviewera usunięty przy sprzątaniu dysku): pełna bramka zielona na M1 po merge'u (544 testy), w tym `us106_t_trigger_chain` (łańcuch 20 000 wyzwalaczy na wątku 1 MiB w debug), `states_compare_by_content`, testy limitów E2048/E2049.
- Testy: FAIL w pierwszej rundzie tylko przez blocker (potwierdzony testem); poza tym 40 000 zmutowanych AST bez paniki, arytmetyka z wyrocznią i128, własności proptest, obserwacje bez przecieku ukrytej informacji.
- Rundy poprawek: 1.
- Rozstrzygnięcia orkiestratora wprowadzone do specyfikacji: tekst komórki `(3, 1)`; miejsce spoza `1..=n` → E3007; `apply` sprawdza legalność tylko swojego kandydata (§10.4, normatywnie); łańcuchy wyzwalaczy dowolnej długości bez limitu stosu (jawny stos zadań, §10.5); limity E2048 (komórki siatki), E2049 (instancje stref i liczników), `MAX_INSTANCES = 1 048 576`; sąsiedzi komórki row-major (§7.5).
- Przekazane dalej: przejście silnika na `rs_dsl::consteval` po merge'u US-104; indeks wyzwalaczy po strefie i klon `Core` przy koszcie (US-110; łańcuch 20 000 trwa ~56 s w debug); `ErrorCode` vs `rs_dsl::Code` (US-111); `count(A to B)` (US-208).

## US-104 Walidacja statyczna i `rulesmith check`

- Commity: `1ea423b`, `6720ff0`, `328fcf0` (implementacja), `1efdb8b`, `e76bb88` (testy testera), `94f9dd2` (runda poprawek), brief UX `d42c74f`, aktualizacja briefów `a2aac33`.
- Produkt: walidator w `rs-dsl` (`validate/`), wspólny ewaluator wyrażeń stałych `rs_dsl::consteval`, potok `check`, polecenie `rulesmith check` (sukces, `-q`, `-v`, `--json` z `result`, `related`, limity 20/100, `--ast`, `check -`, błędy wejścia E5002/E5003/E0009), przebudowa rs-cli zaległa z M0 (rejestr z handlerami, jawny `ExitStatus`, zapis poza `catch_unwind`, skaner flag poleceń). 16 przykładów z briefu daje tekst co do znaku.
- Review: CHANGES (2 major: `fixes.rs` dopasowywał teksty komunikatów parsera — fałszywie „pewna” poprawka `\n}` przy EOF w nawiasie, brak poprawki dla brakującego `:`; 7 minor), po poprawkach POTWIERDZENIE: ROZWIĄZANE.
- UX: CHANGES (2 major: niepewna poprawka `)` po operatorze; mylący komunikat dla składni US-207 w szkicu `rail_sketch.rsm`; 9 minor). Potwierdzenie po poprawkach wykonał orkiestrator (worktree designera usunięty): `check games/rail-sketch/rail_sketch.rsm` daje E1042 z notą o §7.4, `count(heap(which) >= amount }` bez poprawki, `visibility public` z pewnym `:`.
- Testy: FAIL w pierwszej rundzie (każdy kod E2xxx/W2xxx v0 z przypadkiem wywołującym i „prawie”, test różnicowy z walidatorem Pythona na 2397 mutacjach, pętla T-3 z proptest, CLI jako czarna skrzynka): parser zgłaszał tylko pierwszy błąd składni (rozstrzygnięte jako decyzja z US-102 — test zmieniony), kody zależne od źródła i formatowania (pusta sekcja vs brak), wywołanie nazwy predeklarowanej → E2002 zamiast E2008, niezgłaszane nazwy w argumentach błędnych wywołań, niepewna poprawka `elif`, nota dla pliku z samym BOM. Po poprawkach wszystkie testy testera przechodzą (trzy zmienione zgodnie z decyzjami B i D i przykładem UX).
- Rundy poprawek: 1.
- Nowe kody: E1042 (składnia DSL 0 jeszcze nieobsługiwana — do zastąpienia w US-208), E0009, E5002, E5003; spec §14 (sprawdzenia przy tworzeniu gry, brak kaskad, pusta sekcja = brak sekcji), §15 (pomoce, ASCII).
- Przekazane dalej: silnik przechodzi na `rs_dsl::consteval` (dziś własny ewaluator o identycznej semantyce); US-208 usuwa klasyfikację E1042 w `unsupported.rs` dla obsłużonych konstrukcji i opróżnia `NEEDS_US208`; teksty części E1xxx (E1007, E1018, E1019, E1022) zostały w brzmieniu z US-102 (minor UX).
