# Wsiąść do Pociągu: wspólny opis zasad

> **Status danych: prywatne dane testowe.** Ten dokument i pliki `ticket-to-ride.data.json` opisują fakty opublikowanej gry (Ticket to Ride, mapa USA, gra bazowa) wyłącznie jako dane testowe korpusu Rulesmith. Nie publikować (PRD: sekcja „Korpus gier testowych”, decyzja 6; US-206). Zasady są opisane własnymi słowami, bez tekstu instrukcji wydawcy.

Odbiorcy: US-201 (zasady w DSL, `games/ticket-to-ride/`), US-202 (implementacja referencyjna, `reference/ticket-to-ride/`), US-203 (test różnicowy). Obie implementacje powstają niezależnie i opierają się tylko na tym dokumencie, `docs/dsl-spec.md` (format akcji §12, losowość §11, model wykonania §10) i publicznym API z US-106. Ten opis nie projektuje składni DSL ani kodu Rusta.

Części dokumentu:

1. [Zasady gry](#1-zasady-gry): opis dla człowieka.
2. [Dane mapy](#2-dane-mapy): miasta, trasy, bilety, sumy kontrolne, rzeczy niepewne.
3. [Kontrakt jednoznaczności](#3-kontrakt-jednoznaczności): normatywny. Gdy część 1 i część 3 się różnią, rozstrzyga część 3.
4. [Wymagania wobec DSL](#4-wymagania-wobec-dsl): czego DSL v0 nie wyraża.
5. [Wektory kontrolne](#5-wektory-kontrolne).
6. [Otwarte kwestie](#6-otwarte-kwestie).
7. [Załącznik A: tabele danych](#załącznik-a-tabele-danych) (generowane z JSON).

Słowa **musi**, **nie może**, **może** w części 3 są normatywne. Źródłem danych jest [`ticket-to-ride.data.json`](ticket-to-ride.data.json); tabele w załączniku A są z niego wygenerowane i w razie różnicy wygrywa JSON.

## 1. Zasady gry

### 1.1 Elementy

- Mapa USA z 36 miastami połączonymi 100 odcinkami tras. Odcinek ma długość od 1 do 6 pól i kolor jednej z ośmiu barw albo szary. 22 pary miast łączą dwa równoległe odcinki (trasa podwójna).
- 110 kart wagonów: po 12 kart w każdej z ośmiu barw (czarna, niebieska, zielona, pomarańczowa, różowa, czerwona, biała, żółta) i 14 lokomotyw. Lokomotywa zastępuje kartę dowolnej barwy.
- 30 biletów. Bilet wskazuje dwa miasta i liczbę punktów.
- Każdy gracz ma 45 wagonów.
- Premia za najdłuższą trasę: 10 punktów.

### 1.2 Przygotowanie

Talię kart wagonów i talię biletów tasuje się osobno. Każdy gracz dostaje 4 karty wagonów na rękę. Pięć kart z talii odkrywa się jako rynek. Każdy gracz dostaje 3 bilety i zatrzymuje co najmniej 2 z nich, a pozostałe wracają pod spód talii biletów. Zaczyna gracz na miejscu 1.

### 1.3 Tura

W swojej turze gracz robi dokładnie jedną z trzech rzeczy:

1. **Dobiera karty wagonów.** Bierze kartę z rynku albo z wierzchu talii, a potem drugą kartę tak samo. Odkrytą lokomotywę z rynku wolno wziąć tylko jako pierwszą kartę i wtedy jest to jedyna karta w tej turze. Drugą kartą nie może być odkryta lokomotywa. Lokomotywa dobrana z zakrytej talii nie ma ograniczeń. Każdą kartę wziętą z rynku od razu zastępuje karta z talii.
2. **Zajmuje trasę.** Wybiera wolny odcinek, oddaje na stos kart odrzuconych tyle kart, ile pól ma odcinek, i stawia na nim swoje wagony. Karty muszą być w barwie odcinka; na odcinek szary dowolna jedna barwa. Lokomotywy zastępują dowolne z tych kart, także wszystkie. Gracz od razu dostaje punkty za odcinek. Musi mieć dość wagonów.
3. **Dobiera bilety.** Bierze 3 wierzchnie bilety (mniej, jeśli tyle zostało) i zatrzymuje co najmniej jeden. Reszta wraca pod spód talii biletów.

### 1.4 Rynek, talia, trzy lokomotywy

- Rynek ma 5 odkrytych kart. Gdy po uzupełnieniu leżą na nim co najmniej 3 lokomotywy, wszystkie 5 kart idzie na stos odrzuconych i odkrywa się 5 nowych.
- Gdy talia się kończy, stos odrzuconych tasuje się w nową talię. Gdy nie ma ani talii, ani odrzuconych, rynek zostaje niepełny, a dobieranie z talii jest niemożliwe.

### 1.5 Trasy podwójne

- W grze 4–5 graczy jeden gracz nie może zająć obu odcinków tej samej pary; drugi odcinek może zająć ktoś inny.
- W grze 2–3 graczy po zajęciu jednego odcinka pary drugi jest zamknięty dla wszystkich.

### 1.6 Koniec gry

Gdy na końcu tury gracza zostaną mu 0, 1 albo 2 wagony, każdy gracz, także on, ma jeszcze jedną turę. Potem gra się kończy.

### 1.7 Punktacja

- Odcinek długości 1, 2, 3, 4, 5, 6 daje 1, 2, 4, 7, 10, 15 punktów, liczonych od razu przy zajęciu.
- Na koniec bilet, którego miasta łączy ciągła sieć tras gracza, daje jego wartość, a niezrealizowany ją odbiera. Wynik może być ujemny.
- Gracz z najdłuższą ciągłą trasą (ścieżką po własnych odcinkach, bez dwukrotnego przejazdu tym samym odcinkiem, miasta mogą się powtarzać) dostaje 10 punktów. Przy remisie dostają je wszyscy remisujący.
- Wygrywa najwięcej punktów. Remis rozstrzyga liczba zrealizowanych biletów, potem premia za najdłuższą trasę. Dalszy remis to wspólne miejsce.

### 1.8 Uściślenia i odstępstwa od instrukcji

Instrukcja zostawia luki albo zakłada równoczesność, której maszyna stanów nie ma. Kontrakt (część 3) rozstrzyga je tak:

| # | Sprawa | Rozstrzygnięcie | Powód |
|---|---|---|---|
| U-1 | Początkowy wybór biletów jest w instrukcji równoczesny | Kolejno, miejscami 1..n, jako pierwsza tura każdego gracza (tura otwierająca). Gracz widzi przy tym, ile biletów zatrzymali gracze przed nim | Model tur sekwencyjnych (§7.8 specyfikacji). Ujawnia się tylko liczba, nie bilety |
| U-2 | Kiedy tasować odrzucone | Leniwie: dopiero gdy trzeba dobrać kartę z pustej talii, a odrzucone nie są puste | Jedna reguła na wszystkie przypadki, także odrzucone pojawiające się przy pustej talii |
| U-3 | Reguła trzech lokomotyw może się zapętlić (prawie same lokomotywy poza rękami) | Najwyżej 3 wymiany rynku na jedno uzupełnienie | Totalność (D-3) |
| U-4 | Stos odrzuconych | Jawny, bez kolejności | Kolejność przed tasowaniem wynika z identyfikatorów, nie z historii |
| U-5 | Gracz bez żadnej legalnej akcji (wszystkie karty na rękach, brak biletów, nic do zajęcia) | Akcja `pass`, legalna tylko wtedy | Bez niej stan nieterminalny bez akcji (zakleszczenie, §7.8) |
| U-6 | Wszyscy po kolei pasują | Koniec gry z punktacją (`stalemate`) | Stan się nie zmienia, gra trwałaby w nieskończoność |
| U-7 | Bezpiecznik długości | Limit tur `max_turns` (domyślnie 1000) kończy grę z punktacją | Totalność partii, niezmiennik fuzzera (F-1) |
| U-8 | Premia za najdłuższą trasę, gdy nikt nie ma odcinków | Nikt jej nie dostaje | Instrukcja milczy |
| U-9 | Brak drugiej karty do dobrania | Tura kończy się po pierwszej karcie | Instrukcja: dobiera się, co jest dostępne |
| U-10 | Punkty z biletów w trakcie gry | Licznik punktów w trakcie gry zawiera tylko punkty za trasy; bilety i premię dolicza punktacja końcowa | Licznik może być jawny, ukryte cele zostają ukryte (prognoza UX, pkt 8) |

## 2. Dane mapy

### 2.1 Pliki

- [`ticket-to-ride.data.json`](ticket-to-ride.data.json): jedyne źródło danych. Klucze: `constants`, `colors`, `card_faces`, `route_colors`, `route_points`, `cities`, `routes`, `tickets`, `components`, `checks`. Każdy rekord tablicy ma pole `index`, które jest jego pozycją w kolejności kanonicznej.
- Implementacje mogą wczytać JSON w czasie budowania (`include_str!`, generator) albo przepisać dane do kodu lub DSL. W każdym wypadku powinny mieć test, który porównuje ich dane z JSON-em (sumy z `checks` to minimum).

### 2.2 Identyfikatory i kolejność

- **Miasta** (`city`): 36 identyfikatorów `snake_case` w kolejności rosnącej ASCII identyfikatora (`atlanta` … `winnipeg`, `san_francisco` przed `santa_fe`, bo `_` < `t`).
- **Trasy** (`route`): 100 odcinków. Id to `{a}_{b}`, gdzie `a` < `b` w kolejności miast. Odcinki podwójne to `{a}_{b}` i `{a}_{b}_2`; pierwszy z nich ma barwę wcześniejszą w kolejności barw (§3.1), przy dwóch szarych są nie do odróżnienia poza id. Pole `twin` wskazuje drugi odcinek pary albo jest `null`. Kolejność kanoniczna: po (`a`, `b`), w parze najpierw `{a}_{b}`, potem `{a}_{b}_2`. To jest kolejność wartości parametru `route` w akcjach.
- **Bilety** (`ticket`): 30 biletów, id `{a}_{b}` z `a` < `b`, kolejność po (`a`, `b`). Żaden bilet nie łączy miast połączonych bezpośrednio trasą, więc id biletów, tras i miast są rozłączne (sprawdzone skryptem).
- Wszystkie identyfikatory spełniają `[a-z][a-z0-9_]*`, najwyżej 64 znaki (§3.6 specyfikacji).

### 2.3 Sumy kontrolne

Wartości z `checks` w JSON-ie, do testów wczytania danych:

| Wielkość | Wartość |
|---|---|
| miasta | 36 |
| pary miast z trasą | 78 |
| odcinki | 100 |
| pary podwójne | 22 |
| suma długości | 309 |
| długość na barwę | każda z 8 barw 27 pól w 7 odcinkach; szare 93 pola w 44 odcinkach |
| odcinki według długości 1..6 | 9, 36, 20, 16, 10, 9 |
| bilety | 30 |
| suma punktów biletów | 349 |
| suma punktów za wszystkie odcinki | 508 |

Mapa jest spójna (sprawdzone).

### 2.4 Rzeczy niepewne

Dane mapy i biletów są spisane z pamięci, bez wglądu w egzemplarz gry ani w instrukcję. Nie ma w nich żadnej liczby, co do której wiem, że jest zgadnięta. Za poprawnością przemawia to, że każda z ośmiu barw wychodzi dokładnie na 7 odcinków i 27 pól, co odpowiada znanemu wyważeniu barw w oryginale, a 36 miast, 78 par, 22 pary podwójne i 30 biletów zgadzają się ze znanymi liczbami. Nie jest sprawdzone ze źródłem:

- długości i barwy pojedynczych odcinków (zwłaszcza par podwójnych: przypisanie dwóch barw do pary, np. `kansas_city_denver` czarna i pomarańczowa);
- wartości punktowe biletów (suma 349);
- nazwy miast w polu `name` (używane tylko w raporcie).

Dla testu różnicowego to nie ma znaczenia, bo obie implementacje biorą te same dane. Ewentualna poprawka po porównaniu z egzemplarzem gry to zmiana JSON-a, sum z `checks` i wektorów z części 5, w jednej gałęzi dla obu implementacji.

## 3. Kontrakt jednoznaczności

Kontrakt dopowiada §16 specyfikacji. Wszystko, co tu nie jest ustalone, a wpływa na punkty, zajęte trasy, długość partii albo listę legalnych akcji, jest błędem tego dokumentu: zgłaszać orkiestratorowi, nie rozstrzygać po cichu w jednej implementacji.

### 3.1 Dziedziny

| Dziedzina | Wartości w kolejności kanonicznej |
|---|---|
| `color` | `black`, `blue`, `green`, `orange`, `pink`, `red`, `white`, `yellow`, `locomotive`, `gray` (10): 8 barw alfabetycznie, potem `locomotive`, potem `gray` |
| `card_face` | 8 barw, potem `locomotive` (9): twarze kart, które istnieją |
| `route_color` | 8 barw, potem `gray` (9): barwy odcinków |
| `city` | 36 miast z §2.2 |
| `route` | 100 odcinków z §2.2 |
| `ticket` | 30 biletów z §2.2 |
| `player` | miejsca 1..n, n od 2 do 5 |

Nazwy dziedzin są robocze. Normatywne są **wartości** (napisy w JSON-ie akcji, §12.1 specyfikacji) i **kolejność**.

**Dziedzina parametru `face` (rozstrzygnięcie orkiestratora 7).** W DSL wartość enuma należy do jednego enuma (§6.1 specyfikacji), a twarze kart i barwy odcinków mają wspólne wartości. Dlatego parametr `face` akcji `draw_face_up` i `claim_route` ma dziedzinę `color` z 10 wartościami w tej kolejności: `black`, `blue`, `green`, `orange`, `pink`, `red`, `white`, `yellow`, `locomotive`, `gray`. W tej kolejności idą kandydaci. `gray` nie jest twarzą żadnej karty (0 kopii), więc kandydat z `face: gray` nigdy nie jest legalny: rynek nie zawiera szarej karty, a ręka nie ma szarych kart do zapłaty. Lista **legalnych** akcji i jej kolejność są więc identyczne jak przy dziedzinie `card_face` z 9 wartościami (sprawdzone na wszystkich partiach z §5.2: 4459 kroków decyzyjnych, te same listy). Implementacja referencyjna może przeglądać 9 albo 10 wartości; normatywna jest lista legalnych akcji. Ważne tylko, żeby `locomotive` szła po barwach, a `gray` (jeśli w ogóle) na końcu.

**Nazwy w DSL.** Parametr `route` akcji `claim_route` zostaje. Typ krawędzi w DSL nie może się wtedy nazywać `route`, bo nazwa lokalna nie może być równa nazwie globalnej (`E2007`, §6.2 specyfikacji): US-201 nazywa go inaczej (np. `track`). Wartości (identyfikatory odcinków) się nie zmieniają. Parametr karty nazywa się `face`, nie `card`, bo `card` jest słowem kluczowym DSL (`E1018`).

`route_points(L)`: 1→1, 2→2, 3→4, 4→7, 5→10, 6→15.

### 3.2 Komponenty w kolejności id (a)

| Id | Rodzaj | Twarz | Kopie |
|---|---|---|---|
| 0–95 | `train_card` | barwa: id 0–11 `black`, 12–23 `blue`, 24–35 `green`, 36–47 `orange`, 48–59 `pink`, 60–71 `red`, 72–83 `white`, 84–95 `yellow` | 12 na barwę |
| 96–109 | `locomotive` | `locomotive` | 14 |
| 110–139 | `ticket` | bilet o indeksie `id − 110` w kolejności §2.2 | po 1 |

Wzór: karta barwy o indeksie `c` (0..7), kopia `k` (0..11) ma id `12c + k`; lokomotywa kopia `k` (0..13) ma id `96 + k`.

Co jest normatywne, a co informacyjne:

- **Normatywne:** kolejność względna wewnątrz każdej strefy, która może trzymać kilka rodzajów: każda karta `train_card` ma mniejsze id niż każda `locomotive`, a karty barw idą w kolejności barw. Od tego zależy kolejność kart przed tasowaniem odrzuconych (§3.4), czyli wynik losowania. Kolejność biletów między sobą też jest normatywna.
- **Informacyjne:** bezwzględne wartości id i położenie biletów względem kart. Karty i bilety nigdy nie leżą w jednej strefie, więc przesunięcie id biletów (np. inny rodzaj zadeklarowany przed nimi w DSL) niczego nie zmienia.
- **Wagony graczy** (45 na gracza) są identyczne, nie biorą udziału w losowaniu i nie mają id w kontrakcie. Wystarczy licznik `trains_left` na gracza. Jeśli implementacja modeluje je jako żetony, ich id idą po biletach i niczego nie zmieniają.
- To, która fizyczna kopia leży w strefie, nie jest obserwowalne (§7.4 specyfikacji). Ponieważ id kart tej samej twarzy są kolejne, ciąg twarzy w strefie posortowanej po id zależy tylko od tego, ile kart każdej twarzy w niej leży, nie od tego, które kopie.

### 3.3 Model stanu

Strefy (semantyka przechowywania jak w §7.6 specyfikacji: strefa uporządkowana to ciąg z wierzchem na pozycji 0, nieuporządkowana trzyma id rosnąco):

| Strefa | Na klucz | Uporządkowana | Widoczność | Na starcie |
|---|---|---|---|---|
| `train_deck` | | tak | `hidden` | karty 0–109 rosnąco, id 0 na wierzchu |
| `market` | | nie | `public` | pusta |
| `discard` | | nie | `public` | pusta |
| `hand` | gracz | nie | `owner` | pusta |
| `ticket_deck` | | tak | `hidden` | bilety 110–139 rosnąco, id 110 na wierzchu |
| `pending` | gracz | nie | `owner` | pusta |
| `tickets` | gracz | nie | `owner` | pusta |

Liczniki (wszystkie jawne):

| Licznik | Na klucz | Początek | Znaczenie |
|---|---|---|---|
| `score` | gracz | 0 | punkty; w trakcie gry tylko za trasy (U-10) |
| `trains_left` | gracz | 45 | wagony w zapasie |
| `claimed_by` | trasa | 0 | 0 = wolna, inaczej miejsce właściciela |
| `end_turn` | | 0 | 0 = ostatnia runda nie ruszyła; inaczej numer tury (wartość `turns`), po której gra się kończy |
| `passes` | | 0 | liczba kolejnych akcji `pass` |
| `tickets_completed` | gracz | 0 | ustawiany w punktacji końcowej |
| `longest_path` | gracz | 0 | ustawiany w punktacji końcowej |
| `longest_bonus` | gracz | 0 | 1 = dostał premię; ustawiany w punktacji końcowej |

Do tego stan z §10.1 specyfikacji: bieżący gracz, bieżący krok (`choose_tickets`, `main`, `second_draw`), `turns` (ukończone tury, także otwierające), generator zasad, wynik.

Nazwy stref i liczników są zalecane, nie wymagane. US-201 może potrzebować innych albo pomocniczych; US-203 nie porównuje surowych obserwacji, tylko migawkę z §3.12. Gdy DSL użyje innych nazw, US-201 dopisuje tu tabelę odwzorowania.

Zakres `score`: od −1000 do 1000 wystarcza z zapasem (najgorszy możliwy wynik to −349, najlepszy poniżej 508 + 349 + 10).

### 3.4 Procedury pomocnicze

Procedury są częścią semantyki, nie implementacji: obie strony muszą wykonywać ich kroki w tej kolejności, bo od tego zależy zużycie generatora.

**`draw_one(dest)`**, dobranie jednej karty z talii do strefy `dest`:

1. Jeśli `train_deck` jest pusta, a `discard` nie: przenieś wszystkie karty z `discard` do `train_deck` tak, żeby `train_deck` była w kolejności rosnących id z najmniejszym id na wierzchu (pozycja 0), potem potasuj `train_deck` algorytmem §11.4 na strumieniu zasad.
2. Jeśli `train_deck` nie jest pusta: przenieś kartę z wierzchu do `dest`. W przeciwnym razie nic się nie dzieje.

**`fill_market()`**: dopóki `market` ma mniej niż 5 kart, a `train_deck` albo `discard` nie jest pusta, wykonuj `draw_one(market)`.

**`refill_market()`**:

1. `fill_market()`.
2. `resets = 0`. Dopóki `market` ma co najmniej 3 lokomotywy i `resets < 3`: przenieś wszystkie karty z `market` do `discard`, `resets += 1`, `fill_market()`.

Sprawdzenie trzech lokomotyw zależy tylko od liczby lokomotyw, nie od tego, czy rynek jest pełny. Po trzech wymianach rynek zostaje taki, jaki jest, nawet z 3 lub więcej lokomotywami; następne `refill_market()` (np. po kolejnej akcji) znów może go wymienić.

**`can_draw_second()`**: `train_deck` albo `discard` nie jest pusta, albo `market` zawiera kartę inną niż lokomotywa.

**Brana kopia.** Gdy akcja bierze kartę danej twarzy ze strefy nieuporządkowanej (`market`, `hand`), bierze kopię o najmniejszym id (§9.1 specyfikacji). Nie jest to obserwowalne, ale ustala stan.

### 3.5 Przygotowanie (b)

`new_game(rules, n, seed, overrides)`, n od 2 do 5. Jedyny strumień losowości to strumień zasad (strumień 0 z §11.2) ziarna `seed`. Nie ma rzutów (`roll`).

1. Strefy jak w kolumnie „Na starcie” w §3.3, liczniki na wartościach początkowych.
2. Potasuj `train_deck` (110 kart, 109 losowań `uniform`).
3. Potasuj `ticket_deck` (30 biletów, 29 losowań).
4. Rozdaj karty: 4 rundy, w każdej rundzie miejsca 1..n po kolei dostają po jednej karcie z wierzchu `train_deck` do `hand(p)`. Talia ma dość kart, więc bez tasowania.
5. `refill_market()`. Może wymienić rynek. Tasowanie jest tu niemożliwe: przed wypełnieniem rynku talia ma co najmniej 90 kart, a rynek z trzema wymianami bierze najwyżej 20.
6. Rozdaj bilety: 3 rundy, w każdej miejsca 1..n po kolei dostają po jednym bilecie z wierzchu `ticket_deck` do `pending(p)`.
7. Bieżący gracz 1, krok `choose_tickets`, `turns = 0`, brak wyniku.

Warunków końca nie sprawdza się po przygotowaniu.

### 3.6 Kroki tury (d)

Tura to wszystko, co jeden gracz robi, zanim ruch przejdzie na następne miejsce. Tura składa się z jednego albo dwóch kroków decyzyjnych. W każdym kroku gracz wykonuje dokładnie jedną akcję z listy kroku.

| Krok | Akcje w kolejności listy | Kiedy |
|---|---|---|
| `choose_tickets` | `keep_tickets` | tura otwierająca (pierwsza tura każdego gracza, gdy `turns < n`) albo po `draw_tickets` |
| `main` | `draw_face_up`, `draw_from_deck`, `claim_route`, `draw_tickets`, `pass` | początek każdej tury poza otwierającą |
| `second_draw` | `draw_face_up`, `draw_from_deck` | po pierwszym dobraniu karty, gdy wolno dobrać drugą |

Przejścia po akcji:

| Akcja w kroku | Następnie |
|---|---|
| `keep_tickets` w `choose_tickets` | koniec tury |
| `draw_face_up(face: locomotive)` w `main` | koniec tury |
| `draw_face_up(face: c)`, `c` ≠ `locomotive`, w `main` | `second_draw`, jeśli `can_draw_second()` po wykonaniu akcji; inaczej koniec tury |
| `draw_from_deck` w `main` | `second_draw`, jeśli `can_draw_second()` po wykonaniu akcji; inaczej koniec tury |
| `claim_route` w `main` | koniec tury |
| `draw_tickets` w `main` | `choose_tickets` (ta sama tura) |
| `pass` w `main` | koniec tury |
| dowolna akcja w `second_draw` | koniec tury |

**Koniec tury** gracza `p`, w tej kolejności:

1. `turns += 1`.
2. Jeśli `end_turn == 0` i `trains_left(p) <= 2`: `end_turn = turns + n`.
3. Bieżący gracz: następne miejsce (`p mod n + 1`).
4. Bieżący krok: `choose_tickets`, jeśli `turns < n`; inaczej `main`.

Gdy akcja nie kończy tury, bieżący gracz się nie zmienia, a `turns` nie rośnie.

### 3.7 Akcje (c)

Format akcji jak w §12.1 specyfikacji. Parametry w podanej kolejności; kolejność kandydatów to iloczyn dziedzin, pierwszy parametr zmienia się najwolniej (§6.4), `bool` w kolejności `false`, `true`.

| Akcja | Parametry i dziedziny | Liczba kandydatów |
|---|---|---|
| `draw_face_up` | `face: color` | 10 (`gray` nigdy legalny) |
| `draw_from_deck` | brak | 1 |
| `claim_route` | `route: route`, `face: color`, `locomotives: int 0 to 6` | 100 × 10 × 7 = 7000 (`face: gray` nigdy legalny) |
| `draw_tickets` | brak | 1 |
| `keep_tickets` | `keep_1: bool`, `keep_2: bool`, `keep_3: bool` | 8 |
| `pass` | brak | 1 |

Przykład w JSON-ie: `{"player": 2, "action": "claim_route", "args": {"route": "boston_new_york_2", "face": "yellow", "locomotives": 0}}`; forma tekstowa: `claim_route(route: boston_new_york_2, face: yellow, locomotives: 0)`.

Poniżej `p` to wykonujący akcję gracz (`actor`). „Ma k kart twarzy f” znaczy: w `hand(p)` leży co najmniej k kart o twarzy f.

#### `draw_face_up(face)`

- W `main` legalna, gdy `market` zawiera kartę twarzy `face`.
- W `second_draw` legalna, gdy `face` ≠ `locomotive` i `market` zawiera kartę twarzy `face`.
- Efekt: przenieś kartę twarzy `face` (najmniejsze id) z `market` do `hand(p)`; `refill_market()`; `passes = 0`.

#### `draw_from_deck`

- Legalna (w `main` i `second_draw`), gdy `train_deck` albo `discard` nie jest pusta.
- Efekt: `draw_one(hand(p))`; `passes = 0`.
- Nie wywołuje `refill_market()`.

#### `claim_route(route, face, locomotives)`

Niech `L` to długość odcinka, `c` jego barwa (`route_color`), `k = locomotives`, `t` odcinek bliźniaczy (`twin`) albo brak. Kandydat jest legalny, gdy wszystkie warunki są spełnione:

1. `claimed_by(route) == 0`.
2. Jeśli `t` istnieje: przy n ≤ 3 `claimed_by(t) == 0`; przy n ≥ 4 `claimed_by(t) != p`.
3. `trains_left(p) >= L`.
4. `k <= L`.
5. Jeśli `face == locomotive`: `k == L` (zapłata samymi lokomotywami). Jeśli `face` jest barwą: `k < L` oraz (`c == gray` albo `c == face`) oraz gracz ma `L − k` kart twarzy `face`. (`face == gray` nie spełnia tego warunku, bo nie ma szarych kart.)
6. Gracz ma `k` lokomotyw.

Dzięki warunkowi 5 każdy sposób zapłaty (multizbiór kart) ma dokładnie jednego kandydata: brak dublujących się akcji.

Efekt:

1. Jeśli `face` jest barwą: przenieś `L − k` kart twarzy `face` z `hand(p)` do `discard`.
2. Przenieś `k` lokomotyw z `hand(p)` do `discard`.
3. `trains_left(p) -= L`; `claimed_by(route) = p`; `score(p) += route_points(L)`.
4. `refill_market()` (rynek mógł być niepełny, a odrzucone właśnie urosły).
5. `passes = 0`.

#### `draw_tickets`

- Legalna w `main`, gdy `ticket_deck` nie jest pusta.
- Efekt: przenieś `min(3, count(ticket_deck))` biletów z wierzchu `ticket_deck` do `pending(p)`, po jednym; `passes = 0`. Następny krok to `choose_tickets`.

#### `keep_tickets(keep_1, keep_2, keep_3)`

`pending(p)` trzyma od 1 do 3 biletów, rosnąco po id. Pozycja i (od 1) to i-ty bilet w tej kolejności, czyli i-ty w kolejności biletów z §2.2. Niech `m = count(pending(p))`, a `min_keep` = 2 w turze otwierającej (`turns < n`), inaczej 1.

- Legalna, gdy dla każdego i > m `keep_i == false` oraz liczba `true` wśród `keep_1..keep_3` jest ≥ `min_keep`.
- Efekt: bilety z pozycji z `keep_i == true` przechodzą do `tickets(p)`. Pozostałe, w kolejności rosnących id, idą po jednym pod spód `ticket_deck` (więc najmniejsze id z oddanych leży najwyżej z nich, a największe na samym dnie). `pending(p)` jest pusta. `passes = 0`.

Przykład: w turze otwierającej (m = 3, `min_keep` = 2) legalne są w tej kolejności `(false, true, true)`, `(true, false, true)`, `(true, true, false)`, `(true, true, true)`. Przy m = 1 i `min_keep` = 1 legalna jest tylko `(true, false, false)`.

#### `pass`

- Legalna w `main` wtedy i tylko wtedy, gdy żaden kandydat `draw_face_up`, `draw_from_deck`, `claim_route` ani `draw_tickets` nie jest w tym stanie legalny. Wtedy jest jedyną legalną akcją.
- Efekt: `passes += 1`.

#### Kolejność kanoniczna listy legalnych akcji

Jak w §10.3 specyfikacji: akcje w kolejności listy kroku (§3.6), w ramach akcji kandydaci w kolejności iloczynu dziedzin, z listy zostają legalni. Dla `main`:

1. `draw_face_up` dla twarzy `black` … `yellow`, `locomotive` (`gray` nigdy legalny);
2. `draw_from_deck`;
3. `claim_route` po trasach w kolejności §2.2, w ramach trasy po `face` (`black` … `yellow`, `locomotive`; `gray` nigdy legalny), w ramach tego po `locomotives` od 0 do 6;
4. `draw_tickets`;
5. `pass`.

Lista nie jest pusta w żadnym nieterminalnym stanie: w `main` zawsze jest co najmniej `pass`, w `second_draw` wejście wymaga `can_draw_second()`, w `choose_tickets` `pending` ma ≥ 1 bilet (w turze otwierającej 3, bo 3n ≤ 15 ≤ 30), więc `keep_tickets` z samymi `true` na istniejących pozycjach jest legalna.

### 3.8 Koniec gry (e)

Po każdej akcji, po przejściu kroku i ewentualnym końcu tury (§3.6), sprawdza się warunki w tej kolejności; pierwszy spełniony kończy grę:

| # | Warunek (nazwa w wyniku) | Kiedy | Wynik |
|---|---|---|---|
| 1 | `final_round` | `end_turn > 0` i `turns >= end_turn` | punktacja końcowa (`by_score`) |
| 2 | `stalemate` | `passes >= n` | punktacja końcowa |
| 3 | `turn_limit` | `turns >= max_turns` | punktacja końcowa |

- Ostatnia runda: gracz, który skończył turę z ≤ 2 wagonami, ustawia `end_turn` na `turns + n`. Potem gra jeszcze n tur: n − 1 pozostałych graczy i on sam. Gracz, który w ostatniej rundzie też zejdzie do ≤ 2 wagonów, niczego nie zmienia.
- Warunki zależą od `turns` i `passes`, które zmieniają się tylko na końcu tury, więc w praktyce gra kończy się zawsze na końcu tury. W szczególności `pending` gracza, którego tura właśnie się skończyła, jest wtedy pusta; u wszystkich graczy jest pusta, gdy partia kończy się po turach otwierających (zawsze przy domyślnym `max_turns`). Przy `max_turns < n` warunek `turn_limit` może zakończyć partię w turach otwierających, zanim kolejni gracze wybiorą bilety: ich `pending` nie jest wtedy pusta.
- `max_turns` to parametr gry: `int 1 to 100_000`, domyślnie `1_000` (h). Liczy wszystkie tury, także otwierające. Test różnicowy używa wartości domyślnej.
- Wynik (§12.3 specyfikacji): `condition` to nazwa z tabeli, `key` = `null`.

### 3.9 Punktacja końcowa i ranking (f)

Wykonywana raz, gdy warunek z §3.8 kończy grę, bez losowości:

1. Dla każdego gracza `p` w kolejności miejsc i każdego biletu z `tickets(p)` w kolejności id: jeśli `connected(p, a, b)`, `score(p) += punkty` i `tickets_completed(p) += 1`; w przeciwnym razie `score(p) -= punkty`.
2. Dla każdego gracza `longest_path(p) = longest_trail(p)`.
3. `best` = największe `longest_path`. Jeśli `best > 0`, każdy gracz z `longest_path(p) == best` dostaje `score(p) += 10` i `longest_bonus(p) = 1`.
4. Ranking (§10.6 specyfikacji, ranking konkursowy 1, 2, 2, 4) po krotce (`score`, `tickets_completed`, `longest_bonus`), porównywanej leksykograficznie, więcej = lepiej.

Definicje na grafie gracza `G(p)`: wierzchołki to miasta, krawędzie to odcinki z `claimed_by == p`, waga krawędzi to długość odcinka. `G(p)` nie ma krawędzi wielokrotnych, bo gracz nigdy nie ma obu odcinków pary (§3.7, warunek 2).

- `connected(p, a, b)`: w `G(p)` istnieje droga z `a` do `b`. Dla `a ≠ b` (zawsze w danych) wymaga co najmniej jednej krawędzi.
- `longest_trail(p)`: największa suma wag po wszystkich szlakach w `G(p)`. Szlak to ciąg parami różnych krawędzi e1, …, ek (k ≥ 0) z ciągiem wierzchołków v0, …, vk takim, że ei łączy v(i−1) z vi. Wierzchołki mogą się powtarzać, krawędzie nie. Pusty szlak ma wagę 0.

Wartość jest jednoznaczna, algorytm dowolny. Wzorcowy: przeszukiwanie w głąb z każdego wierzchołka z co najmniej jedną krawędzią, z zaznaczaniem użytych krawędzi, maksimum sumy po wszystkich odwiedzonych stanach. Gracz ma najwyżej 45 krawędzi, w praktyce 15–25, a graf jest rzadki, więc koszt jest mały, ale wykładniczy w najgorszym razie; to uwaga dla N-2 (US-205), nie dla poprawności.

### 3.10 Obserwacja (g)

Zgodnie z §10.7 specyfikacji i modelem z §3.3:

| Co | Kto widzi |
|---|---|
| zawartość `market`, `discard` (twarze) | wszyscy |
| liczba kart w `train_deck`, `ticket_deck`, w każdej `hand`, `pending`, `tickets` | wszyscy |
| zawartość `hand(p)`, `pending(p)`, `tickets(p)` | tylko `p` |
| kolejność i zawartość `train_deck`, `ticket_deck` | nikt |
| `claimed_by` każdej trasy, `score`, `trains_left`, `end_turn`, `passes`, liczniki końcowe | wszyscy |
| bieżący gracz, krok, `turns`, parametry, liczba graczy, wynik | wszyscy |
| stan generatora | nikt |

Bilety pozostałych graczy zostają ukryte także po końcu gry; ich skutek widać w `score` i `tickets_completed`. Ukryte liczniki nie są potrzebne (U-10).

### 3.11 Limity (h)

- `max_turns` = 1000 (parametr), bezpiecznik, którego losowe partie nie osiągają: partie botów losowych kończą się po 100–230 turach (część 5).
- Największa lista legalnych akcji w kroku `main` to kilkaset, a przy graczu zbierającym karty ponad 1000 kandydatów `claim_route` (sprawdzone: 1056). Dziedzina `claim_route` (7000) mieści się w limicie 65 536 (§7.9 specyfikacji).
- Jedna akcja wykonuje najwyżej: 4 wypełnienia rynku po ≤ 5 dobrań, każde dobranie z co najwyżej jednym tasowaniem ≤ 110 kart. W jednej akcji tasowanie może nastąpić więcej niż raz (patrz §4, pkt 10).

### 3.12 Co porównuje test różnicowy

US-203 steruje obiema implementacjami tą samą listą akcji (albo tym samym botem wybierającym indeks z listy legalnych akcji) i porównuje:

1. **Po każdej akcji:** bieżący gracz, krok, `turns`; dla każdego gracza `score`, `trains_left`, liczba kart w `hand`, liczba biletów w `tickets`; zbiór zajętych tras z właścicielami; liczby kart w `train_deck`, `discard`, `market` i twarze w `market`.
2. **Na każdym kroku decyzyjnym:** pełna lista legalnych akcji (równość list, nie tylko długości). To najwcześniej wykrywa rozbieżność kolejności i jest warunkiem, żeby bot wybierający indeks i wybierał to samo.
3. **Na końcu:** `condition` i `ranks` wyniku, `score`, `tickets_completed`, `longest_path`, `longest_bonus` każdego gracza, `turns` i liczba wykonanych akcji.

Zakres porównania po każdej akcji (pkt 1) może US-203 zawęzić ze względu na koszt, ale pkt 2 i 3 są minimum.

## 4. Wymagania wobec DSL

Co z tego opisu DSL v0 jeszcze nie wyraża albo wyraża tylko obejściem. Punkt wyjścia: prognoza Designera UX z odbioru US-101 (`docs/handoff.md` na gałęzi `ccr-546d0d6b-gie6r2`, sekcja US-201/US-202) i §18 specyfikacji. Kolumna „Obejście w v0” mówi, czy da się bez zmiany języka; „brak” znaczy, że zmiana jest konieczna. Składnię projektuje US-201.

| # | Potrzeba z kontraktu | Gdzie | Obejście w v0 | Źródło |
|---|---|---|---|---|
| 1 | **Przebieg tury zależny od akcji.** Następny krok wynika z wykonanej akcji i warunku (`second_draw` tylko po dobraniu nie-lokomotywy i przy `can_draw_second()`; `choose_tickets` po `draw_tickets`); tura kończy się po 1 albo 2 krokach. v0 ma stałą listę kroków i nie pomija kroków. | §3.6 | brak (wymuszony `pass` w kroku zawyżałby metrykę ruchów wymuszonych) | UX 1, §18 „Passing or skipping steps” |
| 2 | **Tura otwierająca.** Pierwsze n tur składa się tylko z `choose_tickets` z `min_keep = 2`. | §3.6, §3.7 | warunek `turns < count(players)` w `require` jest w v0; samo pominięcie `main` wymaga pkt 1 | nowe |
| 3 | **Wzorce komponentów.** Zapłata kartami jednej barwy z ręki nieuporządkowanej, branie karty danej twarzy z rynku, liczenie kart twarzy w strefie (`count` z filtrem). W v0 `move N` z nieuporządkowanej strefy z rozróżnialnymi kartami to `E2015`. | §3.4, §3.7 | brak | UX 2, §18 „Component patterns” |
| 4 | **Nierówna liczba kopii.** 12 kart na barwę i 14 lokomotyw. Albo dwa rodzaje (`train_card(color)` i żeton lokomotywy), albo `copies` zależne od wartości pola. Kolejność id z §3.2 (barwy przed lokomotywami) musi się zgadzać. | §3.2 | dwa rodzaje działają w v0, ale wtedy parametr `face: card_face` wskazuje albo barwę, albo inny rodzaj: potrzebne odwzorowanie twarzy na wzorzec (pkt 3) | UX 2, §18 „Wild cards” |
| 5 | **Dziedzina `card_face` z wartością `locomotive`.** Wartość enuma `locomotive` i rodzaj komponentu `locomotive` kolidują w jednej przestrzeni nazw (`E2006`). Napis `locomotive` w akcji jest normatywny, nazwa rodzaju nie. | §3.1 | zmienić nazwę rodzaju (np. `locomotive_card`) | nowe |
| 6 | **Wybór sposobu zapłaty i karty dzikie.** Parametry `face` i `locomotives` z warunkami 4–6 z §3.7. | §3.7 | wyrażalne, jeśli są pkt 3 i 4 | §18 „Wild cards” |
| 7 | **Wybór podzbioru biletów.** Trzy parametry `bool` po pozycjach w `pending`; potrzebny dostęp do i-tego komponentu strefy nieuporządkowanej (w kolejności id) i przeniesienie go. | §3.7 | brak (nie ma indeksowania stref) | UX 4 |
| 8 | **Oddanie biletów pod spód w kolejności id.** `move ... to bottom of ticket_deck` jest w v0, ale wybór, które bilety, wymaga pkt 7. | §3.7 | zależy od pkt 7 | nowe |
| 9 | **Nazwane bloki instrukcji.** `draw_one`, `fill_market`, `refill_market` są potrzebne w przygotowaniu, `draw_face_up` (w dwóch krokach), `draw_from_deck` i `claim_route`. Bez nazwanych bloków ten sam kod w 4–5 miejscach. | §3.4 | kopiowanie bloków (działa, ale łamie „jeden zapis jednej rzeczy”) | UX 6, §18 „market that refills” |
| 10 | **Tasowanie odrzuconych na żądanie, także kilka razy w jednej akcji.** Kontrakt tasuje leniwie wewnątrz `draw_one`. Wyzwalacz `emptied(train_deck)` daje inną semantykę (tasuje od razu, gdy talia się opróżni, i nie widzi kart odrzuconych później) i odpala najwyżej raz na jednostkę wykonania (§10.5), a w jednej akcji, np. `claim_route` z wymianami rynku przy prawie pustej talii, tasowanie może być potrzebne dwa razy. Zapis przez wyzwalacz dałby rozbieżność z referencją. | §3.4 | `if` wewnątrz bloków z pkt 9 | handoff „wyzwalacz drugi raz” |
| 11 | **Pętla ograniczona z warunkiem.** `fill_market` i wymiany rynku to „dopóki, najwyżej k razy”. | §3.4 | `for i in 1 to 5 { if ... }` i `for r in 1 to 3 { if ... }` z licznikiem; działa w v0 | nowe |
| 12 | **Dane tras z atrybutami.** Długość, barwa albo szary, odcinek bliźniaczy. v0 ma krawędź jako `nazwa: a, b` bez atrybutów. | §2.2 | liczniki per `route` ustawiane w `setup` (100 × 3 przypisań) albo łańcuchy `if`; nieczytelne | UX 7, §18 „Data tables” |
| 13 | **Bilety jako dane.** 30 kart o różnych polach (`a`, `b`, `points`), nie iloczyn dziedzin. `card` w v0 tworzy wszystkie kombinacje pól. | §3.2 | brak (iloczyn city × city dałby 1296 kart) | §18 „Data tables” |
| 14 | **Funkcja punktów za odcinek.** `route_points(L)`. | §3.1 | łańcuch `if` w efekcie | §18 „Named helper expressions” |
| 15 | **Właściciel trasy i „brak właściciela”.** | §3.3 | licznik `claimed_by per route: int 0 to 5 = 0` z `seat(actor)`; działa w v0, ale typ „gracz albo nikt” byłby czytelniejszy | UX 5, §18 „no owner” |
| 16 | **Nazwy predeklarowane.** `draw` i `owner` są predeklarowane (`E2006`). Kontrakt ich nie używa (`draw_face_up`, `draw_tickets`, `claimed_by`), ale komunikat `E2006` powinien wyjaśniać, że to nazwa predeklarowana. | §3.7 | nazwy z kontraktu | UX 5 |
| 17 | **Łączność w grafie gracza** (`connected`). | §3.9 | teoretycznie licznik per miasto i 36 przebiegów po 100 trasach na bilet; przy 5 graczach i wielu biletach blisko budżetu 1 000 000 kroków (§10.8). Praktycznie brak | §18 „graph algorithms” |
| 18 | **Najdłuższy szlak** (`longest_trail`). | §3.9 | brak (bez rekurencji i pętli `while`); funkcja wbudowana albo funkcja w Ruście (decyzja 3) | §18 „Longest path” |
| 19 | **`pass` legalny tylko, gdy nic innego nie jest legalne.** Najlepiej predykat „akcja X nie ma legalnego kandydata” albo `pass` dodawany przez silnik, gdy krok nie ma innej legalnej akcji. Bez tego `require` akcji `pass` musi powtórzyć wszystkie warunki legalności `claim_route` w zagnieżdżonym `not any(...)` po trasach, twarzach i liczbie lokomotyw: dwa zapisy tej samej rzeczy, które łatwo rozjechać. | §3.7 | zagnieżdżone `any` z powtórzonymi warunkami, po dodaniu pkt 3 | nowe, §18 „Passing” |
| 20 | **Kolejność „koniec tury, potem warunki”** z licznikiem `end_turn` ustawianym na końcu tury. Potrzebne miejsce na instrukcje wykonywane na końcu tury (zdarzenie „koniec tury”). | §3.6, §3.8 | ustawianie `end_turn` w efektach akcji kończących turę przy założeniu, że DSL wie, które akcje kończą turę (pkt 1) | §18 „Events other than emptied” |
| 21 | **Ukryte liczniki.** Niepotrzebne dzięki U-10: `score` jest jawny i w trakcie gry zawiera tylko punkty za trasy. Świadoma decyzja, nie przeoczenie. | §3.3 | nie dotyczy | UX 8, §18 „Hidden counters” |
| 22 | **Wagony graczy.** Wystarczy licznik `trains_left per player`; komponenty należące do gracza nie są potrzebne. | §3.2 | licznik w v0 | UX 3 |

Pkt 1, 3, 7, 13, 17 i 18 są blokujące dla US-201: bez nich gry nie da się zapisać zgodnie z kontraktem. Pozostałe mają obejście w v0 albo po dodaniu blokujących, ale część (9, 12, 19) jest tak uciążliwa, że warto je dodać razem.

## 5. Wektory kontrolne

Obliczone niezależnym skryptem w Pythonie, napisanym z części 3 tego dokumentu i z generatora z §11 specyfikacji (ten sam, który odtwarza wektory z §11.5). Skrypt nie jest częścią repo. Gdy implementacja daje co innego, najpierw trzeba ustalić, czy błąd jest w implementacji, w skrypcie, czy w opisie; rozstrzyga orkiestrator, a poprawiony wektor wchodzi do tego dokumentu.

Twarze kart podane w kolejności strefy (dla nieuporządkowanych: rosnące id).

### 5.1 Przygotowanie

n = 2, ziarno 42:

| Co | Wartość |
|---|---|
| `hand(1)` | `black`, `orange`, `yellow`, `locomotive` (id 9, 42, 88, 103) |
| `hand(2)` | `black`, `blue`, `green`, `pink` (id 3, 15, 26, 54) |
| `market` | `green`, `orange`, `red`, `white`, `white`; bez wymiany |
| `train_deck` | 97 kart; wierzch: `red`, `orange`, `orange`, `green`, `red` |
| `pending(1)` | `calgary_salt_lake_city`, `houston_winnipeg`, `new_york_seattle` |
| `pending(2)` | `miami_toronto`, `nashville_portland`, `santa_fe_vancouver` |
| `ticket_deck` | 24 bilety; wierzch: `los_angeles_new_york`, `phoenix_portland`, `chicago_los_angeles` |
| legalne akcje miejsca 1 | `keep_tickets(keep_1: false, keep_2: true, keep_3: true)`, `keep_tickets(keep_1: true, keep_2: false, keep_3: true)`, `keep_tickets(keep_1: true, keep_2: true, keep_3: false)`, `keep_tickets(keep_1: true, keep_2: true, keep_3: true)` |

Dalej: miejsce 1 wybiera pierwszą legalną akcję, miejsce 2 ostatnią. W pierwszej turze `main` miejsce 1 ma 123 legalne akcje; pierwsze to `draw_face_up(face: green)`, `draw_face_up(face: orange)`, `draw_face_up(face: red)`, `draw_face_up(face: white)`, `draw_from_deck`, `claim_route(route: atlanta_charleston, face: black, locomotives: 1)`, `claim_route(route: atlanta_charleston, face: orange, locomotives: 1)`, `claim_route(route: atlanta_charleston, face: yellow, locomotives: 1)`, `claim_route(route: atlanta_nashville, face: black, locomotives: 0)`, …, `claim_route(route: atlanta_nashville, face: locomotive, locomotives: 1)`; ostatnie to `claim_route(route: seattle_vancouver_2, face: yellow, locomotives: 0)`, `claim_route(route: seattle_vancouver_2, face: locomotive, locomotives: 1)`, `draw_tickets`.

Inne przygotowania (rynek; `hand(1)`; `pending(1)`):

| n, ziarno | `market` | `hand(1)` | `pending(1)` |
|---|---|---|---|
| 3, 7 | `black`, `pink`, `red`, `white`, `locomotive` | `orange`, `pink`, `red`, `locomotive` | `chicago_santa_fe`, `denver_el_paso`, `new_york_seattle` |
| 4, 1 | `green`, `orange`, `white`, `yellow`, `locomotive` | `black`, `green`, `pink`, `locomotive` | `atlanta_san_francisco`, `calgary_salt_lake_city`, `duluth_houston` |
| 5, 0 | `green`, `pink`, `pink`, `pink`, `white` | `black`, `green`, `green`, `red` | `atlanta_montreal`, `calgary_salt_lake_city`, `miami_toronto` |

### 5.2 Całe partie

Sterownik: w każdym kroku decyzyjnym wybiera indeks z listy legalnych akcji bieżącego gracza. „losowy”: `uniform(len)` (§11.3) na strumieniu 1 tego samego ziarna (§11.2), jedno losowanie na decyzję; „pierwszy”: zawsze indeks 0; „ostatni”: zawsze ostatni indeks. Domyślne parametry. „Tury” liczą także tury otwierające.

| Sterownik | n | Ziarno | Warunek | Tury | Akcje | `score` | `ranks` |
|---|---|---|---|---|---|---|---|
| losowy | 2 | 1 | `final_round` | 98 | 149 | −65, −21 | 2, 1 |
| losowy | 3 | 2 | `final_round` | 166 | 267 | 31, −85, −90 | 1, 2, 3 |
| losowy | 4 | 3 | `final_round` | 189 | 295 | −21, −24, −26, −70 | 1, 2, 3, 4 |
| losowy | 5 | 4 | `final_round` | 228 | 359 | −6, −40, 27, −54, −11 | 2, 4, 1, 5, 3 |
| losowy | 2 | 42 | `final_round` | 103 | 158 | −37, −149 | 1, 2 |
| losowy | 4 | 42 | `final_round` | 197 | 302 | −20, 6, −63, −46 | 2, 1, 4, 3 |
| pierwszy | 2 | 1 | `final_round` | 136 | 217 | 53, 63 | 2, 1 |
| pierwszy | 4 | 42 | `final_round` | 189 | 278 | 43, 0, 12, 54 | 2, 4, 3, 1 |
| ostatni | 3 | 2 | `final_round` | 140 | 225 | −69, −47, −44 | 3, 2, 1 |
| ostatni | 5 | 4 | `final_round` | 210 | 334 | −25, 1, −6, −28, 10 | 4, 2, 3, 5, 1 |

Szczegóły dla dwóch z nich (punkty za trasy przed punktacją końcową; zrealizowane bilety; najdłuższy szlak; liczba zajętych odcinków; wagony na końcu; liczba tasowań odrzuconych; liczba wymian rynku):

| Partia | Za trasy | Bilety | Szlak | Odcinki | Wagony | Tasowania | Wymiany |
|---|---|---|---|---|---|---|---|
| losowy, n = 2, ziarno 1 | 44, 50 | 1, 0 | 10, 27 | 20, 19 | 5, 2 | 1 | 2 |
| pierwszy, n = 2, ziarno 1 | 73, 69 | 0, 0 | 10, 16 | 12, 15 | 3, 0 | 61 | 56 |

Sterownik „pierwszy” bierze zawsze pierwszą kartę z rynku, więc lokomotywy zostają na rynku: to dobry test wymian i tasowań, a ręce rosną do ponad 1000 legalnych akcji.

## 6. Otwarte kwestie

- **Wariant „dobierz 3 karty zamiast 2”** z kryterium M4. Kontrakt ma dwa dobrania na turę na stałe. Jeśli US-201 doda parametr (np. `cards_per_draw`), test różnicowy używa wartości domyślnej, a referencja nie musi go mieć. Do decyzji orkiestratora przy US-201 albo US-408.
- **Weryfikacja danych ze źródłem** (§2.4): po ewentualnej poprawce zmieniają się JSON, `checks` i wektory z części 5.
- **Koszt `claim_route` przy dużych rękach.** Ponad 1000 legalnych akcji na krok wpływa na N-2 (US-205) i na boty; to cecha zasad (każdy sposób zapłaty to inna akcja), nie błąd kontraktu. Gdyby boty potrzebowały mniejszej gałęzistości, zmiana kodowania zapłaty jest zmianą kontraktu dla obu implementacji.
- **Odwzorowanie nazw** stref i liczników DSL na model z §3.3, jeśli US-201 wybierze inne nazwy (dopisać tutaj).

## Załącznik A: tabele danych

Wygenerowane z `ticket-to-ride.data.json`. W razie różnicy wygrywa JSON.

### A.1 Miasta

| # | `city` | Nazwa |
|---|---|---|
| 0 | `atlanta` | Atlanta |
| 1 | `boston` | Boston |
| 2 | `calgary` | Calgary |
| 3 | `charleston` | Charleston |
| 4 | `chicago` | Chicago |
| 5 | `dallas` | Dallas |
| 6 | `denver` | Denver |
| 7 | `duluth` | Duluth |
| 8 | `el_paso` | El Paso |
| 9 | `helena` | Helena |
| 10 | `houston` | Houston |
| 11 | `kansas_city` | Kansas City |
| 12 | `las_vegas` | Las Vegas |
| 13 | `little_rock` | Little Rock |
| 14 | `los_angeles` | Los Angeles |
| 15 | `miami` | Miami |
| 16 | `montreal` | Montreal |
| 17 | `nashville` | Nashville |
| 18 | `new_orleans` | New Orleans |
| 19 | `new_york` | New York |
| 20 | `oklahoma_city` | Oklahoma City |
| 21 | `omaha` | Omaha |
| 22 | `phoenix` | Phoenix |
| 23 | `pittsburgh` | Pittsburgh |
| 24 | `portland` | Portland |
| 25 | `raleigh` | Raleigh |
| 26 | `saint_louis` | Saint Louis |
| 27 | `salt_lake_city` | Salt Lake City |
| 28 | `san_francisco` | San Francisco |
| 29 | `santa_fe` | Santa Fe |
| 30 | `sault_st_marie` | Sault St. Marie |
| 31 | `seattle` | Seattle |
| 32 | `toronto` | Toronto |
| 33 | `vancouver` | Vancouver |
| 34 | `washington` | Washington |
| 35 | `winnipeg` | Winnipeg |

### A.2 Trasy

Kolejność kanoniczna wartości `route`. Kolumna „Bliźniacza” to pole `twin`.

| # | `route` | a | b | Długość | Kolor | Bliźniacza |
|---|---|---|---|---|---|---|
| 0 | `atlanta_charleston` | `atlanta` | `charleston` | 2 | gray |  |
| 1 | `atlanta_miami` | `atlanta` | `miami` | 5 | blue |  |
| 2 | `atlanta_nashville` | `atlanta` | `nashville` | 1 | gray |  |
| 3 | `atlanta_new_orleans` | `atlanta` | `new_orleans` | 4 | orange | `atlanta_new_orleans_2` |
| 4 | `atlanta_new_orleans_2` | `atlanta` | `new_orleans` | 4 | yellow | `atlanta_new_orleans` |
| 5 | `atlanta_raleigh` | `atlanta` | `raleigh` | 2 | gray | `atlanta_raleigh_2` |
| 6 | `atlanta_raleigh_2` | `atlanta` | `raleigh` | 2 | gray | `atlanta_raleigh` |
| 7 | `boston_montreal` | `boston` | `montreal` | 2 | gray | `boston_montreal_2` |
| 8 | `boston_montreal_2` | `boston` | `montreal` | 2 | gray | `boston_montreal` |
| 9 | `boston_new_york` | `boston` | `new_york` | 2 | red | `boston_new_york_2` |
| 10 | `boston_new_york_2` | `boston` | `new_york` | 2 | yellow | `boston_new_york` |
| 11 | `calgary_helena` | `calgary` | `helena` | 4 | gray |  |
| 12 | `calgary_seattle` | `calgary` | `seattle` | 4 | gray |  |
| 13 | `calgary_vancouver` | `calgary` | `vancouver` | 3 | gray |  |
| 14 | `calgary_winnipeg` | `calgary` | `winnipeg` | 6 | white |  |
| 15 | `charleston_miami` | `charleston` | `miami` | 4 | pink |  |
| 16 | `charleston_raleigh` | `charleston` | `raleigh` | 2 | gray |  |
| 17 | `chicago_duluth` | `chicago` | `duluth` | 3 | red |  |
| 18 | `chicago_omaha` | `chicago` | `omaha` | 4 | blue |  |
| 19 | `chicago_pittsburgh` | `chicago` | `pittsburgh` | 3 | black | `chicago_pittsburgh_2` |
| 20 | `chicago_pittsburgh_2` | `chicago` | `pittsburgh` | 3 | orange | `chicago_pittsburgh` |
| 21 | `chicago_saint_louis` | `chicago` | `saint_louis` | 2 | green | `chicago_saint_louis_2` |
| 22 | `chicago_saint_louis_2` | `chicago` | `saint_louis` | 2 | white | `chicago_saint_louis` |
| 23 | `chicago_toronto` | `chicago` | `toronto` | 4 | white |  |
| 24 | `dallas_el_paso` | `dallas` | `el_paso` | 4 | red |  |
| 25 | `dallas_houston` | `dallas` | `houston` | 1 | gray | `dallas_houston_2` |
| 26 | `dallas_houston_2` | `dallas` | `houston` | 1 | gray | `dallas_houston` |
| 27 | `dallas_little_rock` | `dallas` | `little_rock` | 2 | gray |  |
| 28 | `dallas_oklahoma_city` | `dallas` | `oklahoma_city` | 2 | gray | `dallas_oklahoma_city_2` |
| 29 | `dallas_oklahoma_city_2` | `dallas` | `oklahoma_city` | 2 | gray | `dallas_oklahoma_city` |
| 30 | `denver_helena` | `denver` | `helena` | 4 | green |  |
| 31 | `denver_kansas_city` | `denver` | `kansas_city` | 4 | black | `denver_kansas_city_2` |
| 32 | `denver_kansas_city_2` | `denver` | `kansas_city` | 4 | orange | `denver_kansas_city` |
| 33 | `denver_oklahoma_city` | `denver` | `oklahoma_city` | 4 | red |  |
| 34 | `denver_omaha` | `denver` | `omaha` | 4 | pink |  |
| 35 | `denver_phoenix` | `denver` | `phoenix` | 5 | white |  |
| 36 | `denver_salt_lake_city` | `denver` | `salt_lake_city` | 3 | red | `denver_salt_lake_city_2` |
| 37 | `denver_salt_lake_city_2` | `denver` | `salt_lake_city` | 3 | yellow | `denver_salt_lake_city` |
| 38 | `denver_santa_fe` | `denver` | `santa_fe` | 2 | gray |  |
| 39 | `duluth_helena` | `duluth` | `helena` | 6 | orange |  |
| 40 | `duluth_omaha` | `duluth` | `omaha` | 2 | gray | `duluth_omaha_2` |
| 41 | `duluth_omaha_2` | `duluth` | `omaha` | 2 | gray | `duluth_omaha` |
| 42 | `duluth_sault_st_marie` | `duluth` | `sault_st_marie` | 3 | gray |  |
| 43 | `duluth_toronto` | `duluth` | `toronto` | 6 | pink |  |
| 44 | `duluth_winnipeg` | `duluth` | `winnipeg` | 4 | black |  |
| 45 | `el_paso_houston` | `el_paso` | `houston` | 6 | green |  |
| 46 | `el_paso_los_angeles` | `el_paso` | `los_angeles` | 6 | black |  |
| 47 | `el_paso_oklahoma_city` | `el_paso` | `oklahoma_city` | 5 | yellow |  |
| 48 | `el_paso_phoenix` | `el_paso` | `phoenix` | 3 | gray |  |
| 49 | `el_paso_santa_fe` | `el_paso` | `santa_fe` | 2 | gray |  |
| 50 | `helena_omaha` | `helena` | `omaha` | 5 | red |  |
| 51 | `helena_salt_lake_city` | `helena` | `salt_lake_city` | 3 | pink |  |
| 52 | `helena_seattle` | `helena` | `seattle` | 6 | yellow |  |
| 53 | `helena_winnipeg` | `helena` | `winnipeg` | 4 | blue |  |
| 54 | `houston_new_orleans` | `houston` | `new_orleans` | 2 | gray |  |
| 55 | `kansas_city_oklahoma_city` | `kansas_city` | `oklahoma_city` | 2 | gray | `kansas_city_oklahoma_city_2` |
| 56 | `kansas_city_oklahoma_city_2` | `kansas_city` | `oklahoma_city` | 2 | gray | `kansas_city_oklahoma_city` |
| 57 | `kansas_city_omaha` | `kansas_city` | `omaha` | 1 | gray | `kansas_city_omaha_2` |
| 58 | `kansas_city_omaha_2` | `kansas_city` | `omaha` | 1 | gray | `kansas_city_omaha` |
| 59 | `kansas_city_saint_louis` | `kansas_city` | `saint_louis` | 2 | blue | `kansas_city_saint_louis_2` |
| 60 | `kansas_city_saint_louis_2` | `kansas_city` | `saint_louis` | 2 | pink | `kansas_city_saint_louis` |
| 61 | `las_vegas_los_angeles` | `las_vegas` | `los_angeles` | 2 | gray |  |
| 62 | `las_vegas_salt_lake_city` | `las_vegas` | `salt_lake_city` | 3 | orange |  |
| 63 | `little_rock_nashville` | `little_rock` | `nashville` | 3 | white |  |
| 64 | `little_rock_new_orleans` | `little_rock` | `new_orleans` | 3 | green |  |
| 65 | `little_rock_oklahoma_city` | `little_rock` | `oklahoma_city` | 2 | gray |  |
| 66 | `little_rock_saint_louis` | `little_rock` | `saint_louis` | 2 | gray |  |
| 67 | `los_angeles_phoenix` | `los_angeles` | `phoenix` | 3 | gray |  |
| 68 | `los_angeles_san_francisco` | `los_angeles` | `san_francisco` | 3 | pink | `los_angeles_san_francisco_2` |
| 69 | `los_angeles_san_francisco_2` | `los_angeles` | `san_francisco` | 3 | yellow | `los_angeles_san_francisco` |
| 70 | `miami_new_orleans` | `miami` | `new_orleans` | 6 | red |  |
| 71 | `montreal_new_york` | `montreal` | `new_york` | 3 | blue |  |
| 72 | `montreal_sault_st_marie` | `montreal` | `sault_st_marie` | 5 | black |  |
| 73 | `montreal_toronto` | `montreal` | `toronto` | 3 | gray |  |
| 74 | `nashville_pittsburgh` | `nashville` | `pittsburgh` | 4 | yellow |  |
| 75 | `nashville_raleigh` | `nashville` | `raleigh` | 3 | black |  |
| 76 | `nashville_saint_louis` | `nashville` | `saint_louis` | 2 | gray |  |
| 77 | `new_york_pittsburgh` | `new_york` | `pittsburgh` | 2 | green | `new_york_pittsburgh_2` |
| 78 | `new_york_pittsburgh_2` | `new_york` | `pittsburgh` | 2 | white | `new_york_pittsburgh` |
| 79 | `new_york_washington` | `new_york` | `washington` | 2 | black | `new_york_washington_2` |
| 80 | `new_york_washington_2` | `new_york` | `washington` | 2 | orange | `new_york_washington` |
| 81 | `oklahoma_city_santa_fe` | `oklahoma_city` | `santa_fe` | 3 | blue |  |
| 82 | `phoenix_santa_fe` | `phoenix` | `santa_fe` | 3 | gray |  |
| 83 | `pittsburgh_raleigh` | `pittsburgh` | `raleigh` | 2 | gray |  |
| 84 | `pittsburgh_saint_louis` | `pittsburgh` | `saint_louis` | 5 | green |  |
| 85 | `pittsburgh_toronto` | `pittsburgh` | `toronto` | 2 | gray |  |
| 86 | `pittsburgh_washington` | `pittsburgh` | `washington` | 2 | gray |  |
| 87 | `portland_salt_lake_city` | `portland` | `salt_lake_city` | 6 | blue |  |
| 88 | `portland_san_francisco` | `portland` | `san_francisco` | 5 | green | `portland_san_francisco_2` |
| 89 | `portland_san_francisco_2` | `portland` | `san_francisco` | 5 | pink | `portland_san_francisco` |
| 90 | `portland_seattle` | `portland` | `seattle` | 1 | gray | `portland_seattle_2` |
| 91 | `portland_seattle_2` | `portland` | `seattle` | 1 | gray | `portland_seattle` |
| 92 | `raleigh_washington` | `raleigh` | `washington` | 2 | gray | `raleigh_washington_2` |
| 93 | `raleigh_washington_2` | `raleigh` | `washington` | 2 | gray | `raleigh_washington` |
| 94 | `salt_lake_city_san_francisco` | `salt_lake_city` | `san_francisco` | 5 | orange | `salt_lake_city_san_francisco_2` |
| 95 | `salt_lake_city_san_francisco_2` | `salt_lake_city` | `san_francisco` | 5 | white | `salt_lake_city_san_francisco` |
| 96 | `sault_st_marie_toronto` | `sault_st_marie` | `toronto` | 2 | gray |  |
| 97 | `sault_st_marie_winnipeg` | `sault_st_marie` | `winnipeg` | 6 | gray |  |
| 98 | `seattle_vancouver` | `seattle` | `vancouver` | 1 | gray | `seattle_vancouver_2` |
| 99 | `seattle_vancouver_2` | `seattle` | `vancouver` | 1 | gray | `seattle_vancouver` |

### A.3 Bilety

Kolejność kanoniczna biletów; id komponentu z §3.2.

| # | Id komponentu | Bilet | a | b | Punkty |
|---|---|---|---|---|---|
| 0 | 110 | `atlanta_montreal` | `atlanta` | `montreal` | 9 |
| 1 | 111 | `atlanta_new_york` | `atlanta` | `new_york` | 6 |
| 2 | 112 | `atlanta_san_francisco` | `atlanta` | `san_francisco` | 17 |
| 3 | 113 | `boston_miami` | `boston` | `miami` | 12 |
| 4 | 114 | `calgary_phoenix` | `calgary` | `phoenix` | 13 |
| 5 | 115 | `calgary_salt_lake_city` | `calgary` | `salt_lake_city` | 7 |
| 6 | 116 | `chicago_los_angeles` | `chicago` | `los_angeles` | 16 |
| 7 | 117 | `chicago_new_orleans` | `chicago` | `new_orleans` | 7 |
| 8 | 118 | `chicago_santa_fe` | `chicago` | `santa_fe` | 9 |
| 9 | 119 | `dallas_new_york` | `dallas` | `new_york` | 11 |
| 10 | 120 | `denver_el_paso` | `denver` | `el_paso` | 4 |
| 11 | 121 | `denver_pittsburgh` | `denver` | `pittsburgh` | 11 |
| 12 | 122 | `duluth_el_paso` | `duluth` | `el_paso` | 10 |
| 13 | 123 | `duluth_houston` | `duluth` | `houston` | 8 |
| 14 | 124 | `helena_los_angeles` | `helena` | `los_angeles` | 8 |
| 15 | 125 | `houston_kansas_city` | `houston` | `kansas_city` | 5 |
| 16 | 126 | `houston_winnipeg` | `houston` | `winnipeg` | 12 |
| 17 | 127 | `little_rock_winnipeg` | `little_rock` | `winnipeg` | 11 |
| 18 | 128 | `los_angeles_miami` | `los_angeles` | `miami` | 20 |
| 19 | 129 | `los_angeles_new_york` | `los_angeles` | `new_york` | 21 |
| 20 | 130 | `los_angeles_seattle` | `los_angeles` | `seattle` | 9 |
| 21 | 131 | `miami_toronto` | `miami` | `toronto` | 10 |
| 22 | 132 | `montreal_new_orleans` | `montreal` | `new_orleans` | 13 |
| 23 | 133 | `montreal_vancouver` | `montreal` | `vancouver` | 20 |
| 24 | 134 | `nashville_portland` | `nashville` | `portland` | 17 |
| 25 | 135 | `nashville_sault_st_marie` | `nashville` | `sault_st_marie` | 8 |
| 26 | 136 | `new_york_seattle` | `new_york` | `seattle` | 22 |
| 27 | 137 | `oklahoma_city_sault_st_marie` | `oklahoma_city` | `sault_st_marie` | 9 |
| 28 | 138 | `phoenix_portland` | `phoenix` | `portland` | 11 |
| 29 | 139 | `santa_fe_vancouver` | `santa_fe` | `vancouver` | 13 |

## Rozstrzygnięcia orkiestratora

1. Kontrakt dostaje nazwany parametr liczby kart dobieranych w turze (domyślnie 2), bo kryterium M4 sprawdza wariant „dobierz 3 karty zamiast 2”. Obie implementacje go obsługują; test różnicowy w US-203 sprawdza wartość domyślną, a wariant co najmniej na próbce.
2. Lista legalnych akcji ponad 1000 pozycji przy dużej ręce jest na razie akceptowana. Wpływ na wydajność mierzy US-205, na boty US-311+; zmiana kodowania zapłaty byłaby zmianą kontraktu dla obu implementacji naraz.
3. Tura otwierająca z sekwencyjnym wyborem biletów (zamiast równoczesnego) jest przyjęta.
4. Braki DSL v0 z części 4 rozwiązuje nowa story US-207 (specyfikacja) i US-208 (implementacja), przed US-201.
5. Dane mapy spisano bez egzemplarza gry. Przed publikacją czegokolwiek autor porównuje je z oryginałem; do tego czasu wewnętrzna spójność danych jest ważniejsza niż zgodność z oryginałem.
6. Skrypty, którymi policzono wektory kontrolne, są w `tests/spec/ttr_contract/` (zakaz czytania dla sesji US-202).
7. Parametr karty w `draw_face_up` i `claim_route` nazywa się `face`, nie `card`, bo `card` jest słowem kluczowym DSL (US-207). Jego dziedziną jest enum `color` z 10 wartościami (`black` … `yellow`, `locomotive`, `gray`; §3.1): `gray` nigdy nie jest legalny, więc lista legalnych akcji i jej kolejność się nie zmieniają, a wektory z części 5 zmieniły tylko nazwę parametru w tekstach akcji. Parametr `route` zostaje, więc typ krawędzi w DSL nie może się nazywać `route`.
8. Parametr liczby dobieranych kart (doprecyzowanie pkt 1, po US-202): `cards_per_draw: int 1 to 5 = 2`, ostatni w kolejności parametrów gry. Odkryta lokomotywa może być tylko pierwszą kartą tury i kończy dobieranie. Każda dalsza karta podlega zasadom drugiej karty: krok `second_draw` powtarza się, dopóki liczba kart dobranych w tej turze jest mniejsza niż `cards_per_draw` i zachodzi `can_draw_second()`. Krok trzeciej i dalszej karty nadal nazywa się `second_draw` (migawka §3.12 porównuje nazwę kroku). Przy `cards_per_draw = 1` krok `second_draw` nie występuje. Przy wartości domyślnej 2 nic się nie zmienia względem kontraktu.
9. Liczba „4459 kroków decyzyjnych” w §3.1 dotyczyła wszystkich przebiegów weryfikacyjnych autora kontraktu, a nie tylko partii z tabeli §5.2 (suma akcji w tabeli to 2584); nie jest normatywna.
