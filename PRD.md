# PRD: Rulesmith — projektowanie i testowanie logiki planszówek

2026-11-17 · Lukasz · nazwa robocza

> Eksport do Markdowna z dokumentu źródłowego (rewizja 31). W razie rozbieżności rozstrzyga dokument źródłowy.

## Wizja i problem

Rulesmith pozwala projektantowi zapisać zasady planszówki raz i od razu je sprawdzić: boty rozgrywają tysiące partii, a raport pokazuje, co jest zepsute. Ten sam zapis zasad napędza potem grywalny prototyp i gotową grę cyfrową.

Dziś projektant testuje pomysł kartkami i kilkoma partiami ze znajomymi. Problemy z balansem, dominujące strategie i martwe karty wychodzą po tygodniach albo wcale. Przeniesienie gotowej planszówki na komputer oznacza pisanie logiki od zera.

Produkt opiera się na trzech założeniach:

- Jedno źródło prawdy. Zasady żyją w jednym silniku, którego używają boty, testerzy i wydana gra.
- Weryfikacja zamiast intuicji. Każda zmiana zasady dostaje wynik liczbowy w ciągu minut.
- Cele jako testy. Projektant deklaruje, jaka ma być gra, a narzędzie pilnuje tych deklaracji po każdej zmianie.

## Użytkownicy i scenariusze

Pierwszym użytkownikiem jest autor projektu: programista, który projektuje własną grę. Produkt dla projektantów nietechnicznych to etap późniejszy.

| Użytkownik | Etap | Czego potrzebuje |
|---|---|---|
| Projektant-programista (autor) | MVP | Szybkiej pętli od opisu zasad do raportu, z terminala |
| Tester | 2 | Linku do grywalnego prototypu |
| Projektant nietechniczny | 3 | Interfejsu w przeglądarce, bez instalacji i bez czytania DSL |
| Programista gry cyfrowej | 4 | Silnika jako biblioteki z gotowymi botami |

Główna pętla pracy w MVP:

- Projektant opisuje zasady zwykłym językiem w pliku tekstowym.
- Tłumacz (LLM) generuje DSL, listę założeń, pytania o niejasności i scenariusze kontrolne.
- Projektant odpowiada na pytania i zatwierdza scenariusze, które stają się testami zasad.
- Fuzzer szuka zakleszczeń, partii bez końca i martwych elementów.
- Boty rozgrywają partie, a system liczy metryki i sprawdza cele.
- Projektant czyta raport, zmienia zasady i porównuje nowy wariant z poprzednim.

Cel pętli: od zmiany zasady do raportu w mniej niż 10 minut dla gry klasy Wsiąść do Pociągu.

## Zakres

MVP kończy się na symulacjach i raporcie dla jednej gry wzorcowej. Prototyp, mutacje zasad i eksport do gry to kolejne etapy na tym samym silniku.

| Etap | Zawartość | Gra wzorcowa |
|---|---|---|
| 1 (MVP) | Tłumacz opisu na DSL, DSL, silnik zasad, fuzzer, boty (losowy, zachłanny, MCTS), cele jako testy, raport HTML i JSON, CLI | Wsiąść do Pociągu |
| 2 | Grywalny prototyp w przeglądarce przez link, logi ludzi w tych samych metrykach, automat wroga dla gier kooperacyjnych | Pandemic (bazowy) |
| 3 | Strojenie parametrów, mutacje zasad, współprojektant LLM, interfejs webowy | Terraformacja Marsa |
| 4 | Eksport do gry cyfrowej: pakiet zasad, szablon klienta, serwer multiplayer, boty jako przeciwnicy AI | Własna gra autora |

Poza zakresem całego projektu:

- grafika i assety gier,
- gry oparte na negocjacjach, blefie i ukrytych rolach (np. Bang),
- gry zręcznościowe i czasu rzeczywistego,
- ocena frajdy: narzędzie mierzy balans i strukturę, a testy z ludźmi zostają konieczne,
- publikowanie cudzych gier jako zawartości produktu.

Poza MVP: interfejs graficzny, konta użytkowników, chmura i multiplayer.

## Wymagania funkcjonalne MVP

Każde wymaganie ma identyfikator, do którego odwołują się testy i commity.

### Tłumacz zasad

Projektant pisze zasady zwykłym językiem, a model tłumaczy je na DSL. Model działa tylko przy tworzeniu zasad, nigdy w trakcie symulacji.

| ID | Wymaganie |
|---|---|
| T-1 | Wejście: plik z opisem zasad po polsku lub angielsku, a przy zmianach także istniejący DSL. |
| T-2 | Wyjście: plik DSL, lista przyjętych założeń, lista pytań o niejasności i scenariusze kontrolne. |
| T-3 | Każdy wynik przechodzi parser i walidację statyczną. Przy błędach tłumacz dostaje komunikaty i poprawia, domyślnie do 3 prób. |
| T-4 | Model pyta o niejasności zamiast zgadywać. Nierozstrzygnięta niejasność dostaje w DSL jawny znacznik założenia. |
| T-5 | Odczyt zwrotny: narzędzie generuje z AST streszczenie zasad zwykłym językiem. Powstaje ono z szablonów, bez udziału modelu. |
| T-6 | Scenariusze kontrolne: 10–30 krótkich sytuacji „stan, akcja, oczekiwany wynik”. Po zatwierdzeniu stają się testami regresji zasad. |
| T-7 | Przy zmianie zasad tłumacz edytuje istniejący DSL minimalnie i pokazuje diff. Nie generuje pliku od nowa. |
| T-8 | Trzech dostawców modelu za wspólnym interfejsem: subskrypcja Claude przez CLI Claude Code (domyślny), API Anthropic oraz endpoint zgodny z API OpenAI (np. lokalny vLLM). Wybór i parametry (model, adres, klucz ze zmiennej środowiskowej) w konfiguracji projektu i z flagi CLI. |
| T-9 | DSL jest źródłem prawdy i można go edytować ręcznie. Opis słowny jest materiałem wejściowym. |
| T-10 | Prompt tłumacza zawiera specyfikację DSL i przykłady z korpusu. Jest wersjonowany w repo i sprawdzany evalem na korpusie. |


### DSL

DSL jest formalnym, wykonywalnym zapisem zasad i jedynym źródłem prawdy o grze.

| ID | Wymaganie |
|---|---|
| D-1 | Model gry obejmuje: graczy, komponenty (talie, karty, żetony, zasoby, tory), plansze jako grafy i siatki, strefy z widocznością (publiczna, właściciela, ukryta), przygotowanie gry, strukturę tury, akcje (warunki, koszty, efekty), wyzwalacze, warunki końca i punktację. |
| D-2 | Losowość występuje tylko w jawnych operacjach (tasowanie, dobieranie, rzut) na generatorze z ziarnem. |
| D-3 | Język wyrażeń jest całkowity: bez nieograniczonych pętli i rekurencji. Każda akcja kończy się w ograniczonej liczbie kroków. |
| D-4 | Zasady używają wyłącznie liczb całkowitych. |
| D-5 | Postać kanoniczna to AST w JSON ze schematem. Składnia tekstowa jest jego czytelnym zapisem, a formatter daje stabilny wynik i czyste diffy. |
| D-6 | Walidacja statyczna wykrywa: błędy typów, odwołania do nieistniejących elementów, akcje nieosiągalne, brak warunku końca, strefy bez źródła. |
| D-7 | Błędy wskazują linię, kolumnę i propozycję poprawki. Są dostępne jako tekst i jako JSON dla modelu. |
| D-8 | Parametry nazwane (np. liczba dobieranych kart) można nadpisać z CLI bez edycji pliku. |
| D-9 | Plik ma w nagłówku wersję języka. Narzędzie odrzuca nieznane wersje z jasnym komunikatem. |
| D-10 | Niezmienniki i cele projektowe zapisuje się w tym samym języku, w sekcjach `invariants` i `goals`. |
| D-11 | Zakres języka w MVP to wszystko, czego wymagają gry kalibracyjne i Wsiąść do Pociągu. Kolejne konstrukcje wchodzą wraz z kolejnymi grami korpusu. |


### Silnik zasad

Silnik jest czystą maszyną stanów: stan i akcja dają nowy stan, bez grafiki i bez efektów ubocznych.

| ID | Wymaganie |
|---|---|
| E-1 | API: `legal_actions(stan, gracz)`, `apply(stan, akcja)`, `observation(stan, gracz)`, `is_terminal(stan)`, `outcome(stan)`. |
| E-2 | To samo ziarno i ta sama lista akcji dają identyczny hash stanu na każdej platformie. |
| E-3 | Stan jest serializowalny. Partię można zapisać i wczytać w dowolnym momencie. |
| E-4 | Dziennik akcji pozwala odtworzyć partię krok po kroku z ziarna i listy akcji. |
| E-5 | Obserwacja gracza zawiera tylko informacje dla niego widoczne. |
| E-6 | Kopiowanie stanu jest tanie, na potrzeby MCTS. |
| E-7 | Silnik nie zna żadnej konkretnej gry. Całą logikę bierze z DSL. |
| E-8 | Błąd zasad kończy partię kontrolowanym błędem z pełnym kontekstem, nigdy paniką procesu. |


### Fuzzer

Fuzzer rozgrywa losowe i złośliwe partie, żeby znaleźć błędy zasad, zanim trafią na nie boty i ludzie.

| ID | Wymaganie |
|---|---|
| F-1 | Wbudowane niezmienniki: brak błędów wykonania, brak stanu nieterminalnego bez legalnych akcji, koniec partii w limicie tur, zasoby nieujemne, stała liczba komponentów, zgodność powtórki z oryginałem. |
| F-2 | Raport pokrycia: akcje nigdy legalne, karty nigdy zagrane, pola nigdy zajęte. |
| F-3 | Niezmienniki projektanta zapisane w DSL są sprawdzane po każdej akcji. |
| F-4 | Każda awaria zostaje skrócona do najkrótszej sekwencji akcji i zapisana jako plik powtórki. |
| F-5 | Strategie generowania: losowa jednostajna, losowa z preferencją rzadkich akcji, przeciągająca (unika końca gry). |
| F-6 | Scenariusze kontrolne z tłumacza są uruchamiane jako testy przed fuzzingiem. |


### Boty

Trzy poziomy botów tworzą drabinkę umiejętności, na której opierają się metryki.

| ID | Wymaganie |
|---|---|
| B-1 | Bot losowy: jednostajny wybór spośród legalnych akcji. |
| B-2 | Bot zachłanny: wybiera akcję o najlepszej ocenie po jednym ruchu. Domyślna ocena wynika z punktacji w DSL. |
| B-3 | Bot MCTS w wariancie dla informacji niepełnej: losuje ukryty stan zgodny z obserwacją gracza. Budżet w iteracjach lub w czasie. |
| B-4 | Profile strategii: zestawy wag oceny (np. „długie trasy”, „dużo biletów”) definiowane w pliku projektu. Tłumacz może je proponować. |
| B-5 | Boty korzystają wyłącznie z `observation`. Tryb wszechwiedzący jest dostępny tylko jawnie, jako górna granica. |
| B-6 | Wspólny interfejs bota, żeby te same boty działały później jako przeciwnicy AI w grze. |
| B-7 | Bot z tym samym ziarnem podejmuje te same decyzje. |


### Symulacje i metryki

Symulator rozgrywa partie równolegle i liczy metryki, których nie widać po kilku partiach przy stole.

| ID | Wymaganie |
|---|---|
| S-1 | Przebieg określają: liczba partii, liczba graczy, boty na miejscach i ziarno bazowe. Partie liczą się równolegle na wszystkich rdzeniach. |
| S-2 | Surowe wyniki trafiają do pliku JSONL: jedna linia na partię, opcjonalnie z dziennikiem akcji. |
| S-3 | Symulator liczy metryki z tabeli poniżej. |
| S-4 | Każda metryka procentowa ma przedział ufności 95%. |
| S-5 | Porównanie wariantów: dwie wersje zasad lub parametrów na tych samych ziarnach, z różnicami i ich istotnością. |
| S-6 | Długi przebieg można przerwać i wznowić. Postęp widać na żywo w terminalu. |

| Metryka | Co mówi projektantowi |
|---|---|
| Długość partii w turach i akcjach (mediana, p10–p90) | Czy gra mieści się w założonym czasie |
| Wygrane według miejsca przy stole | Przewaga pierwszego gracza |
| Rozkład i rozrzut punktów | Czy partie są wyrównane |
| Zmiany lidera i moment rozstrzygnięcia | Napięcie do końca, efekt kuli śnieżnej |
| Liczba legalnych akcji na decyzję, udział ruchów wymuszonych | Ile realnych decyzji ma gracz |
| Wygrane mocniejszego bota ze słabszym | Udział umiejętności względem losu |
| Użycie elementów i jego związek z wygraną | Martwe i zbyt mocne karty, akcje, pola |
| Macierz profili strategii, każdy z każdym | Strategie dominujące |


### Cele jako testy

Projektant zapisuje, jaka ma być gra, a narzędzie zamienia to w testy uruchamiane po każdej zmianie.

| ID | Wymaganie |
|---|---|
| G-1 | Cele to asercje na metrykach, np. „mediana długości 40–60 tur”, „przewaga pierwszego gracza najwyżej 3 p.p.”, „żaden profil nie wygrywa częściej niż 55%”, „każda trasa zajmowana w co najmniej 5% partii”. |
| G-2 | Cel ma trzy możliwe wyniki: spełniony, niespełniony, nierozstrzygnięty (przedział ufności przecina próg). |
| G-3 | Przy wyniku nierozstrzygniętym symulator dogrywa partie do ustawionego limitu. |
| G-4 | Niespełniony cel daje niezerowy kod wyjścia CLI, do użycia w CI. |
| G-5 | Tłumacz przekłada cele zapisane słownie na asercje. |


### Raport

Raport odpowiada na pytanie, co jest zepsute i czy ostatnia zmiana pomogła.

| ID | Wymaganie |
|---|---|
| R-1 | Jeden samodzielny plik HTML działający offline oraz plik JSON z tymi samymi danymi. |
| R-2 | Układ: status celów na górze, potem metryki z wykresami, tabela elementów i wyniki fuzzera z odnośnikami do powtórek. |
| R-3 | Porównanie dwóch przebiegów obok siebie. |
| R-4 | Tekstowy zapis wybranych partii: najkrótszej, najdłuższej, medianowej i każdej zakończonej awarią. |
| R-5 | Każda liczba ma podane źródło: przebieg, liczbę partii, ziarno i hash pliku DSL. |


### CLI

| Polecenie | Działanie |
|---|---|
| `rulesmith init` | Tworzy projekt gry: opis zasad, konfiguracja, katalog przebiegów |
| `rulesmith translate` | Opis słowny na DSL, z założeniami, pytaniami i scenariuszami |
| `rulesmith check` | Parser, walidacja statyczna, scenariusze kontrolne |
| `rulesmith explain` | Odczyt zwrotny: DSL na zasady zwykłym językiem |
| `rulesmith fuzz` | Fuzzing z niezmiennikami i minimalizacją |
| `rulesmith sim` | Symulacje botów i metryki |
| `rulesmith goals` | Sprawdzenie celów, z kodem wyjścia dla CI |
| `rulesmith report` | HTML i JSON z ostatniego lub wskazanych przebiegów |
| `rulesmith replay` | Odtworzenie partii krok po kroku |
| `rulesmith run` | Cała pętla: check, fuzz, sim, goals, report |


## Wymagania kolejnych etapów

Te wymagania są ramowe: MVP ich nie realizuje, ale nie może ich zablokować. Pilnują tego wymagania N-1, N-3 i N-4.

| Etap | Funkcja | Wymaganie ramowe |
|---|---|---|
| 2 | Prototyp przez link | Silnik w WASM, interfejs generowany z DSL (strefy, karty, plansza-graf), partia przy jednym ekranie i online, logi ludzi w formacie symulatora |
| 2 | Automat wroga | Akcje systemu sterowane talią lub regułą, dla gier kooperacyjnych |
| 3 | Strojenie parametrów | Przeszukiwanie nazwanych parametrów DSL, aż cele przejdą |
| 3 | Mutacje zasad | Biblioteka mechanik jako klocki DSL, warianty oceniane tymi samymi metrykami i celami |
| 3 | Współprojektant | Model proponuje mechaniki w DSL na podstawie tematu i celów, a każda propozycja przechodzi symulację przed pokazaniem |
| 3 | Interfejs webowy | Edycja opisu, uruchamianie przebiegów i raport bez terminala |
| 4 | Eksport do gry | Pakiet: DSL, dane, silnik jako biblioteka natywna i WASM, szablon klienta |
| 4 | Multiplayer | Serwer jako sędzia na tym samym silniku, dziennik akcji jako protokół |
| 4 | Przeciwnicy AI | Boty z drabinki z poziomami trudności i limitem czasu na ruch |


## Wymagania niefunkcjonalne

Determinizm i przenośność są warunkiem obietnicy „te same zasady w narzędziu i w grze”, więc obowiązują od pierwszego commita.

| ID | Obszar | Wymaganie |
|---|---|---|
| N-1 | Determinizm | Identyczny hash stanu dla tego samego ziarna i akcji, natywnie i w WASM. Bez zależności od kolejności iteracji map, zegara i liczb zmiennoprzecinkowych. |
| N-2 | Wydajność | Gra klasy Wsiąść do Pociągu: co najmniej 1 000 losowych partii na sekundę na rdzeń. Pełna pętla `run` (10 000 partii botów prostych i 1 000 partii MCTS) w najwyżej 10 minut na maszynie 8-rdzeniowej. To wartości startowe, do kalibracji po M2. |
| N-3 | Przenośność | Crate'y DSL, silnika i botów kompilują się do `wasm32-unknown-unknown` w CI od początku. Nie używają plików, sieci ani wątków. |
| N-4 | Granice modułów | Silnik i boty są bibliotekami bez zależności od CLI, raportu i tłumacza. |
| N-5 | Lokalność | Wszystko działa lokalnie. Jedyne połączenie sieciowe to wywołanie modelu w `translate`. Bez telemetrii. |
| N-6 | Odtwarzalność | Każdy przebieg zapisuje wersję narzędzia, hash DSL, ziarna i konfigurację. Da się go powtórzyć jednym poleceniem. |
| N-7 | Jakość kodu | `clippy` bez ostrzeżeń, `rustfmt`, brak `unsafe` w crate'ach rdzenia, testy w CI przy każdym commicie. |
| N-8 | Odporność | Żadne wejście (DSL, powtórka, konfiguracja) nie powoduje paniki. Błędy mają kody i kontekst. |
| N-9 | Użycie modelu | `translate` raportuje dostawcę, model, czas i liczbę wywołań, a przy API także tokeny. Po trafieniu na limit lub błąd dostawcy kończy się czytelnym komunikatem i zachowuje dotychczasowy postęp. |
| N-10 | Platformy | Linux, macOS i Windows budowane i testowane w CI. |


## Architektura i stack

Jeden silnik zasad w Ruście obsługuje wszystkie warstwy. MVP to ścieżka od opisu słownego do raportu.

_Diagram architektury (tworzenie zasad, silnik, weryfikacja i kolejne etapy) jest w dokumencie źródłowym._

Ciągłe ramki to MVP, przerywane to kolejne etapy na tym samym silniku. Model językowy działa tylko po lewej stronie, przed DSL.

| Warstwa | Wybór | Uzasadnienie |
|---|---|---|
| Rdzeń: DSL, silnik, boty | Rust, workspace wielu crate'ów | Szybkie symulacje oraz WASM dla etapów 2 i 4 |
| Równoległość | Pula wątków w symulatorze, poza crate'ami rdzenia | Partie są niezależne, a rdzeń zostaje przenośny |
| Parser | Biblioteka do wyboru w M1 | Kryterium to jakość komunikatów błędów |
| Stan i powtórki | Serializacja do JSON i formatu binarnego | Zapis partii, test różnicowy, później multiplayer |
| Losowość | Generator z jawnym ziarnem, osobne strumienie dla zasad i botów | Powtarzalność niezależna od liczby wątków |
| Raport | Statyczny HTML z osadzonymi danymi i wykresami | Działa offline i łatwo go przesłać |
| Tłumacz | Interfejs dostawcy z trzema implementacjami: podproces `claude -p`, klient API Anthropic, klient zgodny z OpenAI (vLLM) | Subskrypcja na co dzień, API i model lokalny tam, gdzie lepiej pasują. Ten sam eval dla wszystkich |
| Testy | Testy własnościowe, powtórki wzorcowe, test różnicowy | Wyrocznie dla agentów |


## Korpus gier testowych

Korpus to znane gry zapisane w DSL. Służą do sprawdzania narzędzia i nie są zawartością produktu.

| Kolejność | Gra | Etap | Co sprawdza |
|---|---|---|---|
| 0 | Nim i Wojna (gry kalibracyjne) | MVP | Znane wyniki: w Nim MCTS musi znaleźć strategię wygrywającą, w Wojnie udział umiejętności musi wyjść zerowy |
| 1 | Wsiąść do Pociągu | MVP | Mapa-graf, zbieranie zestawów, ukryte cele, dobieranie jawne i zakryte |
| 2 | Pandemic (bazowy) | 2 | Kooperacja, automat wroga, strojenie trudności |
| 3 | Terraformacja Marsa | 3 | Setki unikalnych kart, efekty i wyzwalacze, balans korporacji. Wyrocznią różnicową może być otwarta implementacja online |
| 4 | Brass | 3 lub później | Ciężka ekonomia, sieć połączeń, rynek |
| 5 | Slay the Spire (planszowy) | 3 lub później | Kooperacyjny deckbuilder |

Bang zostaje poza korpusem, bo opiera się na ukrytych rolach i blefie.

Nazwy, teksty kart i grafiki cudzych gier zostają w prywatnym repo jako dane testowe. Przed publikacją czegokolwiek potrzebna jest opinia prawnika.

## Kamienie milowe

Sześć kamieni prowadzi do MVP, a każdy kończy się kryterium, które agent sprawdza sam w CI.

| Kamień | Zakres | Kryterium akceptacji |
|---|---|---|
| M0 Szkielet | Workspace, CI (testy, clippy, build WASM), pusty CLI | CI zielone na trzech systemach, `rulesmith --version` działa |
| M1 DSL i silnik | Specyfikacja DSL v0, parser, walidator, formatter, silnik. Nim i Wojna zapisane w DSL | Obie gry rozgrywają 10 000 losowych partii bez błędu. Powtórka z ziarna daje identyczny hash, natywnie i w WASM |
| M2 Wsiąść do Pociągu | Pełne zasady w DSL pisane ręcznie, implementacja referencyjna, test różnicowy | 1 000 000 losowych partii daje w silniku i w implementacji referencyjnej identyczne punkty, zajęte trasy i długość partii. Wydajność z N-2 zmierzona |
| M3 Fuzzer i boty | Niezmienniki, minimalizacja, boty losowy, zachłanny i MCTS | Fuzzer znajduje 5 z 5 celowo wstrzykniętych błędów zasad i skraca każdy do najwyżej 20 akcji. W Nim MCTS wygrywa co najmniej 95% partii z pozycji wygrywających. We Wsiąść do Pociągu MCTS wygrywa z zachłannym, a zachłanny z losowym, istotnie powyżej 50% |
| M4 Metryki, cele, raport | Symulator, metryki, cele, raport HTML i JSON, porównanie wariantów | W Wojnie udział umiejętności jest nieodróżnialny od zera. `rulesmith run` trwa najwyżej 10 minut. Raport pokazuje różnicę dla wariantu „dobierz 3 karty zamiast 2” |
| M5 Tłumacz | `translate`, `explain`, scenariusze kontrolne, eval na korpusie | Z opisu słownego Wsiąść do Pociągu powstaje DSL, który przechodzi test różnicowy z M2 po najwyżej 3 rundach pytań i poprawek |

MVP jest gotowe, gdy pętla z sekcji „Użytkownicy i scenariusze” przechodzi w całości na Wsiąść do Pociągu.

Tłumacz jest na końcu, bo potrzebuje stabilnego DSL i wyroczni z M2. Do tego czasu DSL pisze Claude Code na podstawie specyfikacji. Progi liczbowe są propozycją startową i można je skorygować po pierwszych pomiarach.

## Przekazanie do Claude Code

Każda część systemu ma wyrocznię, którą agent sprawdza sam, bez pytania człowieka.

| Co sprawdzamy | Wyrocznia |
|---|---|
| Silnik i DSL | Test różnicowy z ręczną implementacją referencyjną Wsiąść do Pociągu |
| Determinizm | Hash stanu natywnie i w WASM, powtórki wzorcowe w repo |
| Boty | Nim ze znaną strategią optymalną, drabinka losowy, zachłanny, MCTS |
| Metryki | Wojna (zero umiejętności), gry syntetyczne o znanej przewadze pierwszego gracza |
| Fuzzer | Zestaw celowo zepsutych wariantów zasad |
| Tłumacz | Eval: opis, DSL, test różnicowy, scenariusze kontrolne |

Struktura repo:

```text
rulesmith/
  PRD.md
  CLAUDE.md
  docs/dsl-spec.md
  crates/
    rs-dsl/        parser, AST, walidacja, formatter
    rs-engine/     stan, akcje, interpreter zasad
    rs-bots/       losowy, zachłanny, MCTS
    rs-sim/        równoległy symulator, metryki
    rs-fuzz/       niezmienniki, generatory, minimalizacja
    rs-goals/      asercje na metrykach
    rs-report/     HTML i JSON
    rs-translate/  klient modelu, prompty, eval
    rs-cli/        polecenia
  games/
    nim/  war/  ticket-to-ride/
  reference/
    ticket-to-ride/   implementacja wzorcowa
```

Zasady pracy agentów:

- Jeden kamień milowy to jedna gałąź i jeden zestaw kryteriów. Agent kończy, gdy kryteria przechodzą w CI.
- Implementację referencyjną i silnik piszą osobne sesje, bez wglądu w swój kod, żeby błędy się nie pokrywały.
- `docs/dsl-spec.md` powstaje przed parserem i jest jedynym kontraktem między agentami.
- Commit i test odwołują się do identyfikatora wymagania z tego dokumentu.
- Rozszerzenie DSL wymaga zmiany specyfikacji, przykładu w korpusie i testu w tym samym PR.
- Po M2 fuzzer, boty i raport to trzy niezależne strumienie, które mogą iść równolegle.
- `CLAUDE.md` zawiera polecenia build i test, konwencje oraz zakaz zmian w `reference/` bez zgody człowieka.

`PRD.md` to eksport tego dokumentu do Markdowna.

## Ryzyka

Największe ryzyko to tłumacz, który tworzy poprawny składniowo DSL innej gry niż ta, o którą chodziło projektantowi.

| Ryzyko | Skutek | Ograniczenie |
|---|---|---|
| DSL zgodny składniowo, ale niezgodny z intencją | Symulacje badają inną grę | Scenariusze kontrolne, odczyt zwrotny z AST, lista założeń. Projektant zatwierdza przed symulacją |
| DSL nie wyrazi złożonych efektów kart | Etap 3 staje na Terraformacji Marsa | Język rośnie wraz z korpusem. Efekty nie do wyrażenia trafiają do rejestru funkcji w Ruście (decyzja 3) |
| Boty grają inaczej niż ludzie | Metryki balansu mylą | Drabinka botów i profile strategii, a w etapie 2 porównanie z logami ludzi |
| Interpreter DSL za wolny dla MCTS | Długie przebiegi | N-2 mierzone od M2. W razie potrzeby kompilacja DSL do kodu pośredniego |
| MCTS słaby przy dużej informacji ukrytej | Fałszywe wnioski o strategiach | Tryb wszechwiedzący jako górna granica, jawna pewność wyników w raporcie |
| Prawa do cudzych gier w korpusie | Kłopot przy publikacji | Korpus prywatny, opinia prawnika przed produktem |
| Rozrost zakresu | MVP się nie kończy | Jedna gra w MVP. Nowa funkcja musi służyć kryterium któregoś kamienia |
| Silnik gier z botami już istnieje w świecie akademickim, np. TAG | Słabsze wyróżnienie | Wyróżnikiem jest pętla projektanta: opis słowny, cele jako testy, raport i ścieżka do gry |


## Decyzje

Siedem z ośmiu otwartych pytań jest rozstrzygniętych. Otwarty zostaje tylko wybór własnej gry, który należy do autora.

Ustalone wcześniej: pierwszym użytkownikiem jest autor, zasady powstają z opisu słownego przez LLM, MVP kończy się na symulacjach i raporcie, rdzeń jest w Ruście.

| # | Pytanie | Decyzja | Uzasadnienie |
|---|---|---|---|
| 1 | Składnia tekstowa DSL | Własna, zwięzła składnia z nawiasami klamrowymi, słowa kluczowe po angielsku. Bez YAML | YAML ma pułapki wcięć i typów, a warunki, koszty i efekty i tak wymagają własnego języka wyrażeń. Składnia klamrowa jest bliska językom, które LLM zna najlepiej |
| 2 | Domyślny model tłumacza | Trzech dostawców za jednym interfejsem, wybór w konfiguracji projektu: (1) domyślnie Claude z subskrypcji przez `claude -p`, (2) API Anthropic z kluczem, (3) dowolny endpoint zgodny z API OpenAI, np. lokalny vLLM | Subskrypcja nie generuje dodatkowych kosztów, API daje przewidywalne limity, a vLLM działa lokalnie i offline. Eval z M5 uruchamia się na każdym dostawcy, więc jakość modeli lokalnych da się porównać liczbowo |
| 3 | Furtka dla efektów spoza DSL | Rozszerzanie języka plus rejestr nazwanych funkcji w Ruście, każda z testem. Bez osadzonego języka skryptowego | Funkcje w Ruście zachowują determinizm, wydajność i build do WASM. Skrypt dokłada drugi runtime i ryzyko niedeterminizmu |
| 4 | Język produktu | Opis zasad: polski i angielski. DSL, kod, CLI i raport: angielski. Polski interfejs dopiero w etapie 3 | Rynek docelowy (Steam, BoardGameGeek) jest anglojęzyczny, a jeden język w rdzeniu upraszcza prompty i eval |
| 5 | Nazwa | Rulesmith zostaje nazwą roboczą do końca etapu 2. Sprawdzenie znaku towarowego i domen przed pierwszą publikacją | Nazwa nie blokuje pracy. Prefiks crate'ów `rs-` jest neutralny, więc zmiana nazwy jest tania |
| 6 | Licencja | Repo prywatne do końca MVP. Potem open-core: DSL, silnik i boty na Apache-2.0, a tłumacz, interfejs webowy, strojenie i eksport zamknięte. Korpus cudzych gier nigdy publicznie | Otwarty silnik buduje zaufanie twórców gier i szansę na standard formatu. Pieniądze są w warstwie projektanta |
| 7 | Klient gry w etapie 4 | Klient webowy z etapu 2 (TypeScript, silnik w WASM) opakowany w Tauri do dystrybucji na Steamie. Godot tylko dla gry wymagającej 3D albo rozbudowanej animacji | Jeden interfejs dla prototypu i gry. Planszówki rzadko potrzebują silnika 3D, a stack webowy jest bliski autorowi |

Otwarte:

- Własna gra autora, która zastąpi Wsiąść do Pociągu jako główny przypadek użycia po MVP. Wybór po M4. Kryteria: karty i mapa-graf lub siatka, 2–4 graczy, bez blefu i negocjacji, partia 30–60 minut.
