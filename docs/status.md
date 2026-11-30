# Status realizacji

Aktualizuje orkiestrator po każdym merge'u. Statusy: `todo`, `w toku`, `review`, `zrobione`, `zablokowane`.

## Kamienie

| Kamień | Stan | Gałąź | PR | Raport |
|---|---|---|---|---|
| M0 Szkielet | zakończony, kryterium spełnione (CI #6) | `m0-skeleton` | [#1](https://github.com/lukaszgajownik-og/super-image/pull/1) | [M0.md](https://github.com/lukaszgajownik-og/super-image/blob/m0-skeleton/docs/reports/M0.md) |
| M1 DSL i silnik | w toku | `m1-dsl-engine` | | |

## Stories

| Story | Tytuł | Kamień | Status | Gałąź | Uwagi |
|---|---|---|---|---|---|
| US-001 | Workspace z granicami modułów | M0 Szkielet | zrobione | m0-skeleton | APPROVE, PASS, 0 rund poprawek |
| US-002 | Test granic modułów | M0 Szkielet | zrobione | m0-skeleton | 1 runda poprawek: CRLF, 3 luki w zakazach N-3/N-4 domknięte |
| US-003 | CI na trzech systemach i WASM | M0 Szkielet | zrobione | m0-skeleton | APPROVE, PASS, 0 rund; CI zielone na Linux, macOS, Windows |
| US-004 | Pusty CLI | M0 Szkielet | zrobione | m0-skeleton | 1 runda poprawek (6 błędów testera), APPROVE, UX ACCEPT |
| US-005 | CLAUDE.md i zasady pracy agentów | M0 Szkielet | zrobione | m0-skeleton | APPROVE, PASS, 0 rund |
| US-101 | Specyfikacja DSL v0 | M1 DSL i silnik | zrobione | m1-dsl-engine | 1 runda poprawek (1 blocker, 3 major), potwierdzone przez review, testy i UX |
| US-102 | Parser i AST w JSON | M1 DSL i silnik | zrobione | m1-dsl-engine | 1 runda poprawek (stos na Windows, JSON, trivia, kody); MAX_DEPTH 20 |
| US-103 | Formatter | M1 DSL i silnik | zrobione | m1-dsl-engine | 1 runda poprawek (`///` za kodem, `\r`, pusty `require`) |
| US-104 | Walidacja statyczna i komunikaty błędów | M1 DSL i silnik | zrobione | m1-dsl-engine | 1 runda poprawek (podpowiedzi z informacji strukturalnej parsera, E1042 dla składni US-207) |
| US-105 | Parametry nazwane | M1 DSL i silnik | todo | | |
| US-106 | API maszyny stanów | M1 DSL i silnik | zrobione | m1-dsl-engine | 1 runda poprawek (blocker: stos przy łańcuchu wyzwalaczy; równość stanów; limity) |
| US-107 | Determinizm i losowość z ziarnem | M1 DSL i silnik | w toku | us-107 | Implementer |
| US-108 | Serializacja stanu i powtórki | M1 DSL i silnik | todo | | |
| US-109 | Obserwacje z widocznością | M1 DSL i silnik | w toku | us-109-110 | Implementer (razem z US-110) |
| US-110 | Tanie kopiowanie stanu | M1 DSL i silnik | w toku | us-109-110 | Implementer (razem z US-109) |
| US-111 | Błędy zasad bez paniki | M1 DSL i silnik | todo | | |
| US-112 | Nim i Wojna w DSL | M1 DSL i silnik | todo | | |
| US-201 | Wsiąść do Pociągu w DSL | M2 Wsiąść do Pociągu | todo | | Wspólny opis zasad gotowy (`docs/games/ticket-to-ride.md`); czeka na US-208 |
| US-202 | Implementacja referencyjna | M2 Wsiąść do Pociągu | zrobione | m1-dsl-engine | 1 runda poprawek (kody błędów); różnicowo z Pythonem 961 527 kroków bez rozbieżności |
| US-203 | Test różnicowy | M2 Wsiąść do Pociągu | todo | | |
| US-204 | Powtórki wzorcowe | M2 Wsiąść do Pociągu | todo | | |
| US-205 | Pomiar wydajności | M2 Wsiąść do Pociągu | todo | | |
| US-207 | Rozszerzenie specyfikacji DSL dla Wsiąść do Pociągu | M2 Wsiąść do Pociągu | zrobione | m1-dsl-engine | 1 runda poprawek (2 major review, 1 major UX); szkic zgodny z kontraktem na 14 733 krokach |
| US-208 | Implementacja rozszerzeń DSL | M2 Wsiąść do Pociągu | todo | | Nowa story |
| US-206 | Prywatność korpusu | M2 Wsiąść do Pociągu | todo | | |
| US-301 | Wbudowane niezmienniki | M3a Fuzzer | todo | | |
| US-302 | Niezmienniki projektanta | M3a Fuzzer | todo | | |
| US-303 | Strategie generowania | M3a Fuzzer | todo | | |
| US-304 | Minimalizacja awarii | M3a Fuzzer | todo | | |
| US-305 | Raport pokrycia | M3a Fuzzer | todo | | |
| US-306 | Scenariusze kontrolne jako testy | M3a Fuzzer | todo | | |
| US-307 | Zestaw zepsutych wariantów | M3a Fuzzer | todo | | |
| US-311 | Interfejs bota | M3b Boty | todo | | |
| US-312 | Bot losowy | M3b Boty | todo | | |
| US-313 | Bot zachłanny | M3b Boty | todo | | |
| US-314 | Bot MCTS dla informacji niepełnej | M3b Boty | todo | | |
| US-315 | Profile strategii | M3b Boty | todo | | |
| US-316 | Nim: MCTS znajduje strategię wygrywającą | M3b Boty | todo | | |
| US-317 | Drabinka na Wsiąść do Pociągu | M3b Boty | todo | | |
| US-401 | Równoległy symulator | M4 Metryki, cele, raport | todo | | |
| US-402 | Surowe wyniki w JSONL | M4 Metryki, cele, raport | todo | | |
| US-403 | Metryki przebiegu partii | M4 Metryki, cele, raport | todo | | |
| US-404 | Metryki decyzji i umiejętności | M4 Metryki, cele, raport | todo | | |
| US-405 | Metryki elementów i strategii | M4 Metryki, cele, raport | todo | | |
| US-406 | Przedziały ufności i gry syntetyczne | M4 Metryki, cele, raport | todo | | |
| US-407 | Przerwanie, wznowienie i postęp | M4 Metryki, cele, raport | todo | | |
| US-408 | Porównanie wariantów | M4 Metryki, cele, raport | todo | | |
| US-409 | Cele jako testy | M4 Metryki, cele, raport | todo | | |
| US-410 | Raport HTML i JSON | M4 Metryki, cele, raport | todo | | |
| US-411 | Porównanie przebiegów w raporcie | M4 Metryki, cele, raport | todo | | |
| US-412 | Zapis wybranych partii | M4 Metryki, cele, raport | todo | | |
| US-413 | Odtwarzalność przebiegu | M4 Metryki, cele, raport | todo | | |
| US-414 | init i run | M4 Metryki, cele, raport | todo | | |
| US-501 | Dostawcy modelu | M5 Tłumacz | todo | | |
| US-502 | Tłumaczenie opisu na DSL | M5 Tłumacz | todo | | |
| US-503 | Pętla poprawek | M5 Tłumacz | todo | | |
| US-504 | Pytania zamiast zgadywania | M5 Tłumacz | todo | | |
| US-505 | Odczyt zwrotny explain | M5 Tłumacz | todo | | |
| US-506 | Zatwierdzanie scenariuszy kontrolnych | M5 Tłumacz | todo | | |
| US-507 | Minimalna edycja istniejącego DSL | M5 Tłumacz | todo | | |
| US-508 | Cele i profile ze słów | M5 Tłumacz | todo | | |
| US-509 | Wersjonowany prompt i eval | M5 Tłumacz | todo | | |
| US-510 | Wsiąść do Pociągu z opisu słownego | M5 Tłumacz | todo | | |
| US-511 | Pełna pętla MVP | Gotowość MVP | todo | | |
| US-601 | Silnik w przeglądarce | Etap 2 | todo | | |
| US-602 | Interfejs generowany z DSL | Etap 2 | todo | | |
| US-603 | Partia przy jednym ekranie i online | Etap 2 | todo | | |
| US-604 | Logi ludzi w metrykach | Etap 2 | todo | | |
| US-605 | Automat wroga | Etap 2 | todo | | |
| US-606 | Pandemic w korpusie | Etap 2 | todo | | |
| US-701 | Strojenie parametrów | Etap 3 | todo | | |
| US-702 | Mutacje zasad | Etap 3 | todo | | |
| US-703 | Współprojektant LLM | Etap 3 | todo | | |
| US-704 | Interfejs webowy | Etap 3 | todo | | |
| US-705 | Terraformacja Marsa w korpusie | Etap 3 | todo | | |
| US-706 | Rejestr funkcji w Ruście | Etap 3 | todo | | |
| US-707 | Brass i Slay the Spire w korpusie | Etap 3 | todo | | |
| US-801 | Pakiet eksportu | Etap 4 | todo | | |
| US-802 | Klient do dystrybucji | Etap 4 | todo | | |
| US-803 | Serwer multiplayer | Etap 4 | todo | | |
| US-804 | Przeciwnicy AI | Etap 4 | todo | | |
| US-805 | Własna gra autora | Etap 4 | todo | | |
