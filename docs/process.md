# Proces realizacji

Stories z [user-stories.md](user-stories.md) realizuje zespół subagentów prowadzony przez orkiestratora (główną sesję Claude Code). Definicje ról są w [.claude/agents/](../.claude/agents/). Bieżący stan jest w [status.md](status.md) na gałęzi sesji oraz na stronie postępu (artefakt „Kolejność stories Rulesmith”, źródło w `docs/tracker/rulesmith-stories.html`, obiekt `ST` i `MILESTONES`), którą orkiestrator aktualizuje przy każdej zmianie statusu.

## Role

| Rola | Plik | Co robi | Edytuje kod |
|---|---|---|---|
| Orkiestrator | główna sesja | Wybiera gotowe stories z grafu zależności, przydziela je agentom, merguje gałęzie, pilnuje bramki, prowadzi status | Nie pisze kodu produkcyjnego |
| Implementer | `implementer.md` | Implementuje jedną story z testami jednostkowymi pokrywającymi kryteria | Tak, na gałęzi `us-xxx` |
| Reviewer | `reviewer.md` | Niezależny review diffu bez raportu implementera. Werdykt APPROVE albo CHANGES | Nie |
| Tester | `tester.md` | Testy akceptacyjne jako czarna skrzynka, pełna bramka, kryteria kamieni. Werdykt PASS albo FAIL | Tylko testy, na gałęzi `us-xxx-tests` |
| Designer UX | `ux-designer.md` | Brief UX przed implementacją i odbiór UX po niej, tylko w stories z interfejsem | Tylko `docs/ux/`, na gałęzi `ux-us-xxx` |
| Reporter | `reporter.md` | Po kamieniu: raport z testów, CI i weryfikacji oraz podsumowanie, co powstało | Tylko `docs/reports/`, na gałęzi `report-mx` |

Wszyscy agenci używają modelu Opus.

## Pętla pracy jednej story

1. **Gotowość.** Wszystkie stories z pola „Zależy od” są zmergowane do gałęzi kamienia.
2. **Brief UX** (tylko stories z listy niżej). Designer pisze `docs/ux/US-xxx.md`, orkiestrator merguje brief do gałęzi kamienia.
3. **Implementacja.** Implementer w osobnym worktree, gałąź `us-xxx` od gałęzi kamienia.
4. **Weryfikacja równolegle:** Reviewer ocenia diff, Tester pisze testy akceptacyjne na `us-xxx-tests` i uruchamia bramkę. W stories z interfejsem dochodzi odbiór UX.
5. **Jedna runda poprawek.** Tylko gdy padło CHANGES albo FAIL. Implementer dostaje naraz wszystkie uwagi `blocker`/`major` Reviewera, czerwone testy Testera i uwagi UX `major`, i poprawia je w jednym podejściu. Drugiej rundy nie ma.
6. **Potwierdzenie i decyzja.** Testy Testera i bramka muszą być zielone. Reviewer sprawdza tylko, czy jego wcześniejsze uwagi `blocker`/`major` są rozwiązane, i nie zgłasza nowych. Orkiestrator decyduje ostatecznie:
   - wszystko rozwiązane: merge;
   - zostały uwagi `major` lub `minor`: merge, uwagi trafiają do dziennika kamienia jako dług;
   - został `blocker` (czerwone testy, złamany determinizm, panika w rdzeniu, niespełnione kryterium akceptacji): bez merge'u, story dostaje status `zablokowane` z opisem w `docs/status.md`, a praca idzie dalej tam, gdzie od niej nie zależy.
7. **Merge.** `us-xxx` i `us-xxx-tests` trafiają do gałęzi kamienia (`--no-ff`). Orkiestrator dopisuje wpis do dziennika `docs/reports/Mx-log.md` (werdykty, liczba rund, niezałatwione uwagi minor, odstępstwa), uruchamia bramkę na gałęzi kamienia i pushuje ją.
8. **Kryterium kamienia.** Tester w trybie kamienia sprawdza kryterium z [roadmap.md](roadmap.md) i zapisuje wynik w `docs/reports/Mx-criterion.md`.
9. **Raport kamienia.** Reporter pisze `docs/reports/Mx.md`: podsumowanie, co zostało zaimplementowane, wyniki testów, CI, dług i wnioski. Orkiestrator merguje raport, otwiera PR kamienia do `main` z raportem jako opisem i przechodzi dalej bez czekania.

## Etapy 2–4

Stories etapów 2–4 są ramowe. Przed startem każdego etapu orkiestrator wykonuje krok planowania:

1. Rozpisuje stories etapu na konkretne stories z kryteriami akceptacji, rozmiarem i zależnościami (format jak w MVP, identyfikatory w puli etapu, np. US-611), z udziałem Designera UX dla interfejsu w przeglądarce.
2. Zapisuje je w `docs/user-stories.md` i dopisuje do `docs/status.md`.
3. Dalej pętla jest taka sama jak w MVP. Gałęzie: `e2-prototype`, `e3-designer-tools`, `e4-digital-game`, każda od poprzedniej, z PR do `main` i raportem Reportera (`docs/reports/E2.md` itd.).

Decyzje, które należą do autora (np. wybór własnej gry w etapie 4), orkiestrator zgłasza w statusie i w raporcie, a do czasu decyzji realizuje to, co od niej nie zależy.

## Bramka jakości

```
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo build -p rs-dsl -p rs-engine -p rs-bots --target wasm32-unknown-unknown
```

CI na GitHubie uruchamia to samo na Linuksie, macOS i Windowsie (US-003).

## Równoległość

- Stories z tego samego kroku grafu idą równolegle, każda w osobnym worktree.
- Najwyżej 3 implementerów naraz: kontener ma 4 rdzenie, a każdy worktree kompiluje się osobno.
- US-101 może iść równolegle z M0, a US-202 równolegle z M1.
- Po M2 równolegle idą trzy strumienie: fuzzer (M3a), boty (M3b), metryki z raportem (M4).
- Implementacja referencyjna (US-202) i silnik powstają w osobnych sesjach bez wglądu w swój kod.

## Gałęzie

| Gałąź | Od | Zawartość |
|---|---|---|
| `ccr-546d0d6b-gie6r2` | | Dokumenty, role, `docs/status.md` (tylko tu) |
| `m0-skeleton` | gałąź sesji | M0 |
| `m1-dsl-engine` | `m0-skeleton` | M1 |
| `m2-ticket-to-ride` | `m1-dsl-engine` | M2 |
| `m3-fuzzer-bots` | `m2-ticket-to-ride` | M3a i M3b |
| `m4-metrics-report` | `m2-ticket-to-ride` | M4, z merge'em `m3-fuzzer-bots`, gdy story potrzebuje botów lub fuzzera |
| `m5-translator` | `m4-metrics-report` (po scaleniu M3) | M5 i US-511 |

Gałęzie stories (`us-xxx`, `us-xxx-tests`, `ux-us-xxx`) i raportów (`report-mx`) są lokalne. Na GitHub trafiają gałęzie kamieni i PR kamienia do `main`.

## Stories z udziałem Designera UX

US-004 (CLI), US-101 (składnia DSL), US-207 (rozszerzenie składni DSL, odbiór UX po implementacji), US-104 (komunikaty błędów), US-108 (`replay`), US-407 (postęp), US-409 (`goals`), US-410, US-411, US-412 (raport), US-414 (`run`), US-504 (plik pytań), US-505 (`explain`), US-507 (diff zmian).

## Konwencje

- Commit: `US-xxx: opis po angielsku`, w treści `Refs:` z identyfikatorami wymagań.
- Test: komentarz z identyfikatorem story i wymagań, np. `// US-107 E-2 N-1`.
- Zmiana DSL: specyfikacja, przykład w `games/` i test w tej samej gałęzi.
- Kod, CLI, komunikaty i raport po angielsku. Dokumentacja projektu po polsku.
