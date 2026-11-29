# Rulesmith: etapy projektu

Dokument rozpisuje [PRD](../PRD.md) na etapy i kamienie milowe. User stories do każdego kamienia są w [user-stories.md](user-stories.md). Identyfikatory wymagań (T-, D-, E-, F-, B-, S-, G-, R-, N-) pochodzą z PRD.

## Etapy produktu

| Etap | Cel | Dla kogo | Gra wzorcowa | Koniec etapu |
|---|---|---|---|---|
| 1 (MVP) | Pętla od opisu zasad do raportu w terminalu | Projektant-programista (autor) | Wsiąść do Pociągu | Pełna pętla z PRD przechodzi na Wsiąść do Pociągu w mniej niż 10 minut |
| 2 | Grywalny prototyp przez link i porównanie botów z ludźmi | Tester | Pandemic (bazowy) | Tester gra w prototyp z linku, a jego partia trafia do tych samych metryk co boty |
| 3 | Narzędzie, które samo proponuje i stroi zasady, z interfejsem webowym | Projektant nietechniczny | Terraformacja Marsa | Projektant przechodzi pętlę w przeglądarce, bez terminala i bez czytania DSL |
| 4 | Eksport do gry cyfrowej | Programista gry cyfrowej | Własna gra autora | Własna gra autora działa jako gra z multiplayerem i przeciwnikami AI na tym samym silniku |

Etapy 2–4 są ramowe. MVP ich nie realizuje, ale nie może ich zablokować, czego pilnują N-1 (determinizm natywnie i w WASM), N-3 (rdzeń kompiluje się do WASM) i N-4 (silnik i boty bez zależności od CLI, raportu i tłumacza).

## Etap 1: MVP

Sześć kamieni milowych. Każdy to jedna gałąź i zestaw kryteriów, które agent sprawdza sam w CI.

```mermaid
flowchart LR
  M0[M0 Szkielet] --> M1[M1 DSL i silnik]
  M1 --> M2[M2 Wsiąść do Pociągu]
  M2 --> M3F[M3a Fuzzer]
  M2 --> M3B[M3b Boty]
  M2 --> M4R[M4 Raport i cele]
  M3B --> M4S[M4 Metryki na drabince botów]
  M4R --> M4S
  M3F --> M5[M5 Tłumacz]
  M4S --> M5
  M5 --> MVP((MVP))
```

Po M2 fuzzer, boty i raport idą równolegle. Raport i cele można budować na bocie losowym, a metryki zależne od drabinki botów (udział umiejętności, macierz profili) domykają się po M3b.

### M0 Szkielet

**Cel:** repo, w którym od pierwszego commita obowiązują determinizm, przenośność i granice modułów.

- Workspace Rust z crate'ami ze struktury repo w PRD, puste moduły.
- CI na Linuksie, macOS i Windowsie: testy, `clippy` bez ostrzeżeń, `rustfmt`, build rdzenia do `wasm32-unknown-unknown`.
- Test granic modułów: rdzeń nie zależy od CLI, raportu ani tłumacza.
- Pusty CLI z dziesięcioma poleceniami z PRD, `CLAUDE.md`, szablon PR.

**Kryterium akceptacji:** CI zielone na trzech systemach, `rulesmith --version` działa.

**Wymagania:** N-3, N-4, N-7, N-10. **Stories:** US-001 – US-005.

### M1 DSL i silnik

**Cel:** dwie proste gry zapisane w DSL rozgrywają się deterministycznie w silniku, natywnie i w WASM.

- `docs/dsl-spec.md` v0 powstaje przed parserem i jest kontraktem między agentami.
- Parser, AST w JSON ze schematem, formatter, walidator statyczny, komunikaty błędów.
- Silnik: API maszyny stanów, losowość z ziarnem, serializacja stanu, dziennik akcji, obserwacje.
- Nim i Wojna w DSL jako gry kalibracyjne.

**Kryterium akceptacji:** obie gry rozgrywają 10 000 losowych partii bez błędu. Powtórka z ziarna daje identyczny hash, natywnie i w WASM.

**Wymagania:** D-1 – D-11, E-1 – E-8, N-1, N-8. **Stories:** US-101 – US-112.

### M2 Wsiąść do Pociągu

**Cel:** pierwsza prawdziwa gra w DSL i wyrocznia, która mówi, czy silnik liczy ją poprawnie.

- Pełne zasady Wsiąść do Pociągu w DSL, pisane ręcznie na podstawie specyfikacji.
- Niezależna implementacja referencyjna w `reference/`, pisana w osobnej sesji, bez wglądu w silnik.
- Test różnicowy silnika z implementacją referencyjną, powtórki wzorcowe w repo.
- Pierwszy pomiar wydajności.

**Kryterium akceptacji:** 1 000 000 losowych partii daje w silniku i w implementacji referencyjnej identyczne punkty, zajęte trasy i długość partii. Wydajność z N-2 zmierzona.

**Wymagania:** D-11, E-2, E-4, N-1, N-2. **Stories:** US-201 – US-208. US-207 (rozszerzenie specyfikacji DSL) może iść równolegle z M1; dodane po przygotowaniu wspólnego opisu zasad, który wykazał 6 braków DSL v0 blokujących zapis gry.

### M3 Fuzzer i boty

**Cel:** narzędzie samo znajduje błędy zasad, a boty tworzą drabinkę umiejętności.

- M3a Fuzzer: niezmienniki wbudowane i projektanta, strategie generowania, minimalizacja do pliku powtórki, raport pokrycia, scenariusze kontrolne jako testy.
- M3b Boty: wspólny interfejs, bot losowy, zachłanny i MCTS dla informacji niepełnej, profile strategii.

**Kryterium akceptacji:** fuzzer znajduje 5 z 5 celowo wstrzykniętych błędów zasad i skraca każdy do najwyżej 20 akcji. W Nim MCTS wygrywa co najmniej 95% partii z pozycji wygrywających. We Wsiąść do Pociągu MCTS wygrywa z zachłannym, a zachłanny z losowym, istotnie powyżej 50%.

**Wymagania:** F-1 – F-6, B-1 – B-7. **Stories:** US-301 – US-307 (fuzzer), US-311 – US-317 (boty).

### M4 Metryki, cele, raport

**Cel:** projektant dostaje liczby, cele jako testy i raport, który mówi, co jest zepsute i czy zmiana pomogła.

- Równoległy symulator z wynikami w JSONL, metryki z przedziałami ufności, porównanie wariantów.
- Cele jako asercje na metrykach, trójwartościowe, z kodem wyjścia dla CI.
- Raport HTML i JSON, porównanie przebiegów, zapis wybranych partii.
- `rulesmith init` i `rulesmith run` łączące całą pętlę bez tłumacza.

**Kryterium akceptacji:** w Wojnie udział umiejętności jest nieodróżnialny od zera. `rulesmith run` trwa najwyżej 10 minut. Raport pokazuje różnicę dla wariantu „dobierz 3 karty zamiast 2”.

**Wymagania:** S-1 – S-6, G-1 – G-4, R-1 – R-5, N-2, N-6. **Stories:** US-401 – US-414.

### M5 Tłumacz

**Cel:** projektant zaczyna od opisu zasad zwykłym językiem, a nie od DSL.

- Interfejs dostawcy modelu z trzema implementacjami: `claude -p`, API Anthropic, endpoint zgodny z OpenAI.
- `translate` z założeniami, pytaniami, scenariuszami kontrolnymi i pętlą poprawek po błędach parsera.
- `explain`: odczyt zwrotny z AST, z szablonów, bez modelu.
- Minimalna edycja istniejącego DSL z diffem, cele słowne na asercje.
- Wersjonowany prompt i eval na korpusie dla każdego dostawcy.

**Kryterium akceptacji:** z opisu słownego Wsiąść do Pociągu powstaje DSL, który przechodzi test różnicowy z M2 po najwyżej 3 rundach pytań i poprawek.

**Wymagania:** T-1 – T-10, G-5, B-4, N-5, N-9. **Stories:** US-501 – US-510.

### Gotowość MVP

MVP jest gotowe, gdy pętla z PRD przechodzi w całości na Wsiąść do Pociągu (US-511): opis słowny, tłumaczenie z pytaniami, zatwierdzone scenariusze, fuzzing, symulacje, cele, raport i porównanie wariantu z poprzednim, od zmiany zasady do raportu w mniej niż 10 minut.

## Etap 2: prototyp i ludzie

- Silnik w WASM w przeglądarce, interfejs generowany z DSL: strefy, karty, plansza-graf.
- Partia przy jednym ekranie i online przez link.
- Logi partii ludzi w formacie symulatora i porównanie z botami w raporcie.
- Automat wroga dla gier kooperacyjnych: akcje systemu sterowane talią lub regułą.
- Pandemic (bazowy) w korpusie.

**Stories:** US-601 – US-606.

## Etap 3: narzędzie dla projektanta

- Strojenie nazwanych parametrów DSL, aż cele przejdą.
- Biblioteka mechanik jako klocki DSL i mutacje zasad oceniane tymi samymi metrykami.
- Współprojektant LLM: propozycje mechanik w DSL, każda po symulacji.
- Interfejs webowy: edycja opisu, przebiegi i raport bez terminala, polski interfejs.
- Terraformacja Marsa w korpusie, potem Brass i Slay the Spire (planszowy). Rejestr funkcji w Ruście dla efektów spoza DSL.

**Stories:** US-701 – US-707.

## Etap 4: gra cyfrowa

- Pakiet eksportu: DSL, dane, silnik jako biblioteka natywna i WASM, szablon klienta.
- Klient webowy z etapu 2 opakowany w Tauri do dystrybucji na Steamie.
- Serwer multiplayer jako sędzia na tym samym silniku, dziennik akcji jako protokół.
- Boty z drabinki jako przeciwnicy AI z poziomami trudności i limitem czasu na ruch.
- Własna gra autora jako gra wzorcowa.

**Stories:** US-801 – US-805.

## Decyzje do podjęcia w trakcie

| Decyzja | Kiedy | Kto |
|---|---|---|
| Biblioteka parsera (kryterium: jakość komunikatów błędów) | M1 | Agent, z uzasadnieniem w PR |
| Kalibracja progów N-2 i progów z kryteriów kamieni | Po M2 i po pierwszych pomiarach | Autor |
| Własna gra autora (karty i mapa-graf lub siatka, 2–4 graczy, bez blefu i negocjacji, 30–60 minut) | Po M4 | Autor |
| Sprawdzenie znaku towarowego i domen dla nazwy | Przed pierwszą publikacją | Autor |
| Opinia prawnika o korpusie cudzych gier | Przed publikacją czegokolwiek | Autor |
