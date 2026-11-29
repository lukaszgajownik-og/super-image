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
