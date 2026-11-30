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
