# Dziennik M2

Wpisy dopisuje orkiestrator przy każdym merge'u story. Źródło dla raportu Reportera. Stories M2 przygotowawcze (US-207) idą równolegle z M1 i są mergowane do `m1-dsl-engine`.

## Przygotowanie: wspólny opis zasad Wsiąść do Pociągu

- Commit `8a82ac4` (agent w roli implementera, zadanie orkiestratora): `docs/games/ticket-to-ride.md` (kontrakt jednoznaczności dla US-201 i US-202), `docs/games/ticket-to-ride.data.json` (prywatne dane testowe; mapa spisana bez egzemplarza gry, sumy kontrolne w `checks`), wektory kontrolne w części 5, skrypty w `tests/spec/ttr_contract/` (zakaz czytania dla sesji US-202).
- Wynik: 6 braków DSL v0 blokujących zapis gry → nowe stories US-207 i US-208, US-201 zależy od US-208.
- Rozstrzygnięcia orkiestratora w opisie zasad: parametr liczby dobieranych kart (wariant M4), >1000 legalnych akcji akceptowane do US-205, sekwencyjna tura otwierająca, `card` → `face`.

## US-207 Rozszerzenie specyfikacji DSL dla Wsiąść do Pociągu

- Commity: `fa6f1b6`, `7430846`, `2cc1b24` (implementacja i korekta kontraktu `card` → `face`), `fb46dd0`, `7bc09ba` (narzędzia testera), `2102966` (runda poprawek).
- Produkt: konstrukcje dla 22 potrzeb gry (warunki kroków `when:`/`repeat:`/`otherwise: pass`, wzorce komponentów, `at`, `move x to z`, procedury i `do`, tabele, `faces`, tabela krawędzi z polami, `parallel`, `connected`, `longest_trail`, `turn_end`, comprehension z filtrem, wartości kontekstowe), szkic gry `games/rail-sketch/rail_sketch.rsm` (dane wymyślone), DSL zostaje w wersji `dsl 0`.
- Review: CHANGES (2 major: sprzeczność semantyki filtrów §8.5 vs §8.1/§10.8; brak przykładu w `games/`; 10 minor), po poprawkach POTWIERDZENIE: ROZWIĄZANE.
- Testy: PASS w pierwszej rundzie. Tester napisał od zera interpreter nowych konstrukcji (`tests/spec/rsm_exec.py`) i niezależną implementację kontraktu (`ttr_hand.py`); szkic uruchomiony na danych kontraktu odtwarza wszystkie wektory kontrolne, a listy legalnych akcji zgadzają się na 14 733 krokach decyzyjnych (74 partie, n = 2..5, różne sterowniki, puste talie). `connected` i `longest_trail` zgodne z pełnym przeglądem na 1000 losowych multigrafach. Po rundzie poprawek tester potwierdził, że zmiany implementera w jego narzędziach są wierne nowej specyfikacji.
- UX: CHANGES (1 major: pomoc E2009 nie pasowała do nowych przypadków; 12 minor), po poprawkach ACCEPT.
- Rundy poprawek: 1.
- Odstępstwa przyjęte: ściąga §2 ma 87 linii (brief US-101: ~60, sufit UX ~90), 64 słowa kluczowe (brief: 40–60); trzy implikacje przez `or` w `claim_route` z komentarzami.
- Nowe kody: E1039–E1041, E2040–E2047, E3014–E3017 (E1038 należy do US-102), `on: emptied` bez strefy → E2038.
- Zmiana semantyki względem v0: warunki końca gry sprawdzane przed startem tury następnego gracza (§10.10).
- Przekazane dalej (US-208): implementacja wszystkich konstrukcji w parserze, walidatorze, formatterze i silniku; złote AST i schemat z US-102 trzeba odświeżyć; `longest_trail` może być wykładnicze (US-205, US-301); fuzzer i symulator limitują też liczbę akcji (`repeat:` nie zwiększa `turns`).

## US-202 Implementacja referencyjna

- Commity: `93b5c25`, `d2ebf57` (implementacja), `e12de5f`, `a0c3f6f` (testy testera), `398b2ed` (runda poprawek).
- Produkt: crate `reference/ticket-to-ride` (`rs-reference-ttr`, non-core, bez zależności od crate'ów Rulesmith — test `independence.rs`), napisany tylko z kontraktu `docs/games/ticket-to-ride.md`, §11, §12 i §16 specyfikacji; własny generator z §11; sterowniki (losowy, pierwszy, ostatni) do US-203. Implementer potwierdził, że nie czytał silnika, DSL ani skryptów kontraktu.
- Review: APPROVE w pierwszej rundzie (5 minor), kod sprawdzony linia po linii z częścią 3 kontraktu.
- Testy: FAIL w pierwszej rundzie tylko przez kod błędu (wartość spoza typu parametru dawała E3007 zamiast E3012). Test różnicowy z niezależną implementacją kontraktu w Pythonie (`tests/spec/ttr_hand.py`, krzyżowo z `ttr_contract.py`): 4344 partie, 961 527 kroków decyzyjnych, pełne listy legalnych akcji i migawki z ukrytymi strefami — 0 rozbieżności (n = 2..5, różne sterowniki, puste talie, warianty `cards_per_draw` 1, 3, 5). Po poprawkach wszystkie testy testera przechodzą.
- Rundy poprawek: 1.
- Rozstrzygnięcia: kolejność kodów w `apply` jak w §10.4 (E3008, E3012, E3007), `apply` sprawdza tylko swojego kandydata, `cards_per_draw` zgodnie z pkt 8 rozstrzygnięć kontraktu; referencja nie implementuje `observation` (US-203 porównuje migawki §3.12). Orkiestrator zatwierdził zmiany w `reference/` (dev-dep `proptest`) jako część US-202.
