# Rulesmith: user stories

User stories do etapów i kamieni milowych z [roadmap.md](roadmap.md). Kolejność realizacji wynika z pól „Zależy od” i jest opisana w [process.md](process.md). Każda story wskazuje wymagania z [PRD](../PRD.md), a commit i test, które ją realizują, odwołują się do tych identyfikatorów.

## Konwencje

**Persony**

| Persona | Kto to | Etap |
|---|---|---|
| Projektant | Projektant-programista, autor projektu. Pracuje w terminalu | MVP |
| Opiekun | Ten sam autor w roli osoby rozwijającej Rulesmith (repo, CI, jakość) | MVP |
| Tester | Gra w prototyp z linku, nie instaluje niczego | 2 |
| Projektant nietechniczny | Pracuje w przeglądarce, nie czyta DSL | 3 |
| Programista gry | Buduje grę cyfrową na silniku Rulesmith | 4 |

**Definition of Done** dla każdej story:

- Kryteria akceptacji są pokryte testami uruchamianymi w CI.
- Test i commit zawierają identyfikator story i wymagań, np. `US-107 E-2 N-1`.
- CI zielone na Linuksie, macOS i Windowsie, `clippy` bez ostrzeżeń, `rustfmt`.
- Zmiana DSL idzie w jednym PR ze zmianą `docs/dsl-spec.md`, przykładem w korpusie i testem.
- Brak zmian w `reference/` bez zgody człowieka.

**Rozmiar:** S to do jednego dnia pracy agenta, M do trzech, L powyżej trzech i do rozbicia przy planowaniu kamienia.

---

## M0 Szkielet

### US-001 Workspace z granicami modułów · S

**Zależy od:** nic. **Odblokowuje:** US-002, US-003, US-004, US-005, US-101.

**Jako** opiekun **chcę** workspace Rust z crate'ami ze struktury repo w PRD, **aby** granice modułów obowiązywały od pierwszego commita.

- Workspace zawiera `rs-dsl`, `rs-engine`, `rs-bots`, `rs-sim`, `rs-fuzz`, `rs-goals`, `rs-report`, `rs-translate`, `rs-cli`.
- Katalogi `games/`, `reference/`, `docs/` istnieją zgodnie z PRD.
- Crate'y rdzenia (`rs-dsl`, `rs-engine`, `rs-bots`) mają `#![forbid(unsafe_code)]`.
- Wymagania: N-4, N-7.

### US-002 Test granic modułów · S

**Zależy od:** US-001. **Odblokowuje:** US-106.

**Jako** opiekun **chcę**, żeby CI odrzucał zależność rdzenia od CLI, raportu, tłumacza, plików, sieci i wątków, **aby** silnik dało się później użyć w przeglądarce i w grze.

- Test (np. na `cargo metadata`) kończy się błędem, gdy `rs-dsl`, `rs-engine` lub `rs-bots` zależą od `rs-cli`, `rs-report`, `rs-translate` lub `rs-sim`.
- Lista dozwolonych zależności zewnętrznych rdzenia jest jawna w repo.
- Wymagania: N-3, N-4.

### US-003 CI na trzech systemach i WASM · M

**Zależy od:** US-001. **Odblokowuje:** US-005, US-102, US-107.

**Jako** opiekun **chcę** CI uruchamiane przy każdym commicie, **aby** regresje przenośności i jakości wychodziły od razu.

- Macierz: Linux, macOS, Windows. Kroki: `cargo test`, `cargo clippy -- -D warnings`, `cargo fmt --check`.
- Osobny krok buduje crate'y rdzenia dla `wasm32-unknown-unknown`.
- Wymagania: N-3, N-7, N-10.

### US-004 Pusty CLI · S

**Zależy od:** US-001. **Odblokowuje:** US-108.

**Jako** projektant **chcę** polecenie `rulesmith` z listą poleceń, **aby** od początku znać kształt narzędzia.

- `rulesmith --version` wypisuje wersję narzędzia.
- `rulesmith --help` pokazuje `init`, `translate`, `check`, `explain`, `fuzz`, `sim`, `goals`, `report`, `replay`, `run`.
- Niezaimplementowane polecenie kończy się czytelnym komunikatem i niezerowym kodem wyjścia.
- Wymagania: CLI, N-8.

### US-005 CLAUDE.md i zasady pracy agentów · S

**Zależy od:** US-001, US-003. **Odblokowuje:** nic.

**Jako** opiekun **chcę** `CLAUDE.md` z poleceniami build i test oraz konwencjami, **aby** kolejne sesje agentów pracowały tak samo.

- `CLAUDE.md` opisuje polecenia build i test, konwencję identyfikatorów w commitach i testach, zasadę „jeden kamień, jedna gałąź”, zakaz zmian w `reference/` bez zgody człowieka.
- Szablon PR zawiera pola: story, wymagania, kryteria akceptacji.
- Wymagania: Przekazanie do Claude Code.

---

## M1 DSL i silnik

### US-101 Specyfikacja DSL v0 · M

**Zależy od:** US-001. **Odblokowuje:** US-102.

**Jako** opiekun **chcę** `docs/dsl-spec.md` przed parserem, **aby** silnik, implementacja referencyjna i tłumacz miały jeden kontrakt.

- Specyfikacja opisuje model gry z D-1: graczy, komponenty, plansze-grafy i siatki, strefy z widocznością, przygotowanie, strukturę tury, akcje (warunki, koszty, efekty), wyzwalacze, warunki końca i punktację.
- Składnia klamrowa, słowa kluczowe po angielsku (decyzja 1), wersja języka w nagłówku (D-9).
- Język wyrażeń jest całkowity i tylko na liczbach całkowitych (D-3, D-4). Losowość tylko w jawnych operacjach (D-2).
- Sekcje `params`, `invariants` i `goals` (D-8, D-10).
- Zawiera pełne przykłady Nim i Wojny.
- Wymagania: D-1 – D-4, D-8 – D-11.

### US-102 Parser i AST w JSON · M

**Zależy od:** US-101, US-003. **Odblokowuje:** US-103, US-104, US-106.

**Jako** projektant **chcę**, żeby plik DSL był parsowany do AST w JSON ze schematem, **aby** narzędzia i model pracowały na jednej postaci kanonicznej.

- Parser czyta składnię tekstową z US-101 i zwraca AST zgodny z JSON Schema w repo.
- Nieznana wersja języka w nagłówku kończy się jasnym komunikatem (D-9).
- Wybór biblioteki parsera uzasadniony w PR jakością komunikatów błędów.
- Wymagania: D-5, D-9.

### US-103 Formatter · S

**Zależy od:** US-102. **Odblokowuje:** nic.

**Jako** projektant **chcę** formatter dający stabilny wynik, **aby** zmiany zasad dawały czyste diffy.

- `format(format(x)) == format(x)` i `parse(format(x)) == parse(x)`, sprawdzane testem własnościowym.
- Wymagania: D-5.

### US-104 Walidacja statyczna i komunikaty błędów · M

**Zależy od:** US-102. **Odblokowuje:** US-105, US-111, US-112.

**Jako** projektant **chcę** dostać błędy zasad przed uruchomieniem partii, **aby** nie szukać ich w symulacjach.

- Walidator wykrywa: błędy typów, odwołania do nieistniejących elementów, akcje nieosiągalne, brak warunku końca, strefy bez źródła.
- Każdy błąd ma kod, linię, kolumnę i propozycję poprawki, w tekście i w JSON.
- Dla każdej klasy błędu jest przypadek testowy w repo.
- `rulesmith check` uruchamia parser i walidację, kod wyjścia niezerowy przy błędzie.
- Wymagania: D-6, D-7, N-8.

### US-105 Parametry nazwane · S

**Zależy od:** US-104, US-106. **Odblokowuje:** US-201, US-408.

**Jako** projektant **chcę** nadpisać parametr (np. liczbę dobieranych kart) bez edycji pliku, **aby** szybko sprawdzać warianty.

- Parametry z sekcji `params` mają typ i wartość domyślną.
- API silnika przyjmuje nadpisania. CLI przyjmuje `--param nazwa=wartość`.
- Nieznany parametr lub zła wartość daje błąd walidacji.
- Wymagania: D-8.

### US-106 API maszyny stanów · M

**Zależy od:** US-102, US-002. **Odblokowuje:** US-105, US-107, US-109, US-110, US-111, US-202.

**Jako** opiekun **chcę** silnik jako czystą maszynę stanów, **aby** boty, fuzzer, symulator i później gra używały tego samego kodu.

- API: `legal_actions(stan, gracz)`, `apply(stan, akcja)`, `observation(stan, gracz)`, `is_terminal(stan)`, `outcome(stan)`.
- Silnik nie zawiera kodu żadnej konkretnej gry, całą logikę bierze z AST.
- Wymagania: E-1, E-7.

### US-107 Determinizm i losowość z ziarnem · M

**Zależy od:** US-106, US-003. **Odblokowuje:** US-108, US-112.

**Jako** projektant **chcę**, żeby to samo ziarno i te same akcje dawały ten sam stan, **aby** każdą partię dało się powtórzyć.

- Generator z jawnym ziarnem, osobne strumienie dla zasad i botów.
- Hash stanu jest identyczny natywnie i w WASM, sprawdzane w CI.
- Brak zależności od kolejności iteracji map, zegara i liczb zmiennoprzecinkowych.
- Wymagania: D-2, E-2, N-1.

### US-108 Serializacja stanu i powtórki · M

**Zależy od:** US-107, US-004. **Odblokowuje:** US-112, US-203, US-204.

**Jako** projektant **chcę** zapisać partię i odtworzyć ją krok po kroku, **aby** zrozumieć, co się w niej stało.

- Stan serializuje się do JSON i formatu binarnego, zapis i odczyt dają identyczny hash.
- Dziennik akcji z ziarnem odtwarza partię. Powtórka sprawdza hash po każdym kroku.
- `rulesmith replay plik` wypisuje partię krok po kroku.
- Wymagania: E-3, E-4, N-6.

### US-109 Obserwacje z widocznością · S

**Zależy od:** US-106. **Odblokowuje:** US-112.

**Jako** projektant **chcę**, żeby gracz widział tylko to, co widzi przy stole, **aby** boty nie oszukiwały.

- `observation` ukrywa strefy ukryte i strefy właściciela innych graczy.
- Test: dwie partie różniące się tylko ukrytą informacją dają tę samą obserwację.
- Wymagania: E-5.

### US-110 Tanie kopiowanie stanu · S

**Zależy od:** US-106. **Odblokowuje:** US-205.

**Jako** opiekun **chcę** tanie kopiowanie stanu, **aby** MCTS mógł robić tysiące symulacji na ruch.

- Benchmark kopiowania stanu w repo, wynik zapisany jako punkt odniesienia.
- Wymagania: E-6.

### US-111 Błędy zasad bez paniki · S

**Zależy od:** US-104, US-106. **Odblokowuje:** US-112.

**Jako** projektant **chcę**, żeby błąd w zasadach kończył partię kontrolowanym błędem, **aby** jeden zły plik nie zabijał całego przebiegu.

- Błąd zasad zwraca kod błędu, stan, akcję i miejsce w DSL.
- Fuzzing wejścia parsera i powtórek nie wywołuje paniki.
- Wymagania: E-8, N-8.

### US-112 Nim i Wojna w DSL · M

**Zależy od:** US-104, US-107, US-108, US-109, US-111. **Odblokowuje:** US-201.

**Jako** projektant **chcę** gry kalibracyjne o znanych wynikach, **aby** sprawdzać narzędzie na grach, których wynik znam.

- `games/nim` i `games/war` przechodzą `rulesmith check`.
- Każda gra rozgrywa 10 000 losowych partii bez błędu.
- Powtórki wzorcowe obu gier w repo dają identyczny hash natywnie i w WASM.
- Wymagania: D-11, N-1. **Kryterium M1.**

---

## M2 Wsiąść do Pociągu

### US-201 Zasady Wsiąść do Pociągu w DSL · L

**Zależy od:** US-112, US-105, US-208. **Odblokowuje:** US-203, US-204, US-205, US-206.

**Jako** projektant **chcę** pełne zasady Wsiąść do Pociągu w DSL, **aby** sprawdzać narzędzie na prawdziwej grze.

- Mapa-graf z trasami pojedynczymi i podwójnymi, karty wagonów z lokomotywami, bilety jako ukryte cele, dobieranie z jawnego rzędu i zakrytej talii, najdłuższa trasa, koniec gry i punktacja.
- Rozszerzenia DSL potrzebne tej grze trafiają do specyfikacji w tym samym PR.
- Plik przechodzi `rulesmith check`.
- Wymagania: D-1, D-11.

### US-202 Implementacja referencyjna · L

**Zależy od:** US-106. **Odblokowuje:** US-203.

**Jako** opiekun **chcę** niezależną implementację Wsiąść do Pociągu w Ruście, **aby** mieć wyrocznię dla silnika i DSL.

- Kod w `reference/ticket-to-ride`, pisany w osobnej sesji, bez wglądu w silnik i plik DSL. Wspólny jest tylko opis zasad i format akcji.
- To samo API co silnik (US-106), żeby oba dało się sterować tą samą listą akcji.
- Wymagania: Przekazanie do Claude Code.

### US-203 Test różnicowy · M

**Zależy od:** US-201, US-202, US-108. **Odblokowuje:** US-301, US-306, US-311.

**Jako** opiekun **chcę** porównywać silnik z implementacją referencyjną na milionie partii, **aby** wiedzieć, że DSL i interpreter liczą grę poprawnie.

- Na tych samych ziarnach i akcjach oba dają identyczne punkty, zajęte trasy i długość partii.
- Pierwsza rozbieżność zapisuje się jako minimalna powtórka.
- W CI chodzi skrócona wersja, pełny milion jako zadanie nocne lub ręczne.
- Wymagania: E-2, E-4. **Kryterium M2.**

### US-204 Powtórki wzorcowe · S

**Zależy od:** US-201, US-108. **Odblokowuje:** nic.

**Jako** opiekun **chcę** zestaw powtórek wzorcowych w repo, **aby** każda zmiana silnika, która zmienia przebieg partii, była widoczna.

- Kilkanaście powtórek z oczekiwanym hashem i wynikiem, sprawdzanych natywnie i w WASM.
- Świadoma zmiana wymaga regeneracji powtórek w tym samym PR.
- Wymagania: N-1.

### US-205 Pomiar wydajności · S

**Zależy od:** US-201, US-110. **Odblokowuje:** nic.

**Jako** opiekun **chcę** benchmark losowych partii, **aby** wiedzieć, ile brakuje do N-2.

- Benchmark mierzy partie na sekundę na rdzeń dla Wsiąść do Pociągu i zapisuje wynik w repo.
- Cel startowy: co najmniej 1 000 partii na sekundę na rdzeń. Wynik poniżej celu otwiera zadanie optymalizacji, nie blokuje M2.
- Wymagania: N-2.

### US-207 Rozszerzenie specyfikacji DSL dla Wsiąść do Pociągu · M

**Zależy od:** US-101. **Odblokowuje:** US-208.

**Jako** projektant **chcę**, żeby DSL wyrażał zasady Wsiąść do Pociągu bez obejść, **aby** pierwsza prawdziwa gra dała się zapisać tak czytelnie jak Nim i Wojna.

- Specyfikacja `docs/dsl-spec.md` dostaje konstrukcje wymienione jako blokujące w części 4 `docs/games/ticket-to-ride.md`: przebieg tury zależny od wykonanej akcji (kroki warunkowe), wzorce komponentów (zapłata kartami jednej barwy, branie po twarzy, liczenie kart danej twarzy), dostęp do i-tego komponentu strefy, karty z danymi (bilety), funkcja `connected` i `longest_trail` (wbudowana albo z rejestru funkcji, decyzja 3).
- Uciążliwe obejścia z części 4 mają rozwiązanie albo jawną decyzję „zostaje obejście”: nazwane bloki instrukcji, atrybuty tras (tabela krawędzi), predykat legalności dla `pass`, kolizje nazw predeklarowanych.
- Semantyka nowych konstrukcji jest jednoznaczna w sensie §16 (kolejność, identyfikatory, RNG), a wektory z §11.5 i zachowanie Nim i Wojny się nie zmieniają.
- Narzędzia w `tests/spec/` obejmują nowe konstrukcje (gramatyka, przykłady, kody błędów).
- Wymagania: D-1, D-11, D-3, N-1.

### US-208 Implementacja rozszerzeń DSL · L

**Zależy od:** US-207, US-104, US-106. **Odblokowuje:** US-201.

**Jako** projektant **chcę**, żeby parser, walidator i silnik obsługiwały rozszerzenia z US-207, **aby** US-201 mogła zapisać i uruchomić Wsiąść do Pociągu.

- Parser, schemat AST, formatter, walidator i silnik obsługują wszystkie konstrukcje z US-207, z testami i kodami błędów.
- Nim i Wojna dają te same wyniki i hashe co przed rozszerzeniem (powtórki wzorcowe z M1).
- Wymagania: D-1, D-5, D-6, E-1, E-7, N-1.

### US-206 Prywatność korpusu · S

**Zależy od:** US-201. **Odblokowuje:** nic.

**Jako** autor **chcę**, żeby nazwy, teksty kart i dane cudzych gier były oznaczone jako dane testowe, **aby** nic z nich nie trafiło do publicznej wersji.

- Repo jest prywatne. Katalogi gier z korpusu mają plik z informacją o statusie danych.
- Wymagania: Korpus gier testowych, decyzja 6.

---

## M3a Fuzzer

### US-301 Wbudowane niezmienniki · M

**Zależy od:** US-203. **Odblokowuje:** US-302, US-303, US-304, US-305.

**Jako** projektant **chcę**, żeby fuzzer sam szukał zakleszczeń i partii bez końca, **aby** nie znajdować ich przy stole.

- Po każdej akcji sprawdza: brak błędów wykonania, brak stanu nieterminalnego bez legalnych akcji, koniec partii w limicie tur, zasoby nieujemne, stała liczba komponentów, zgodność powtórki z oryginałem.
- `rulesmith fuzz` z limitem partii lub czasu.
- Wymagania: F-1.

### US-302 Niezmienniki projektanta · S

**Zależy od:** US-301. **Odblokowuje:** US-307.

**Jako** projektant **chcę** dopisać własne niezmienniki w sekcji `invariants`, **aby** narzędzie pilnowało reguł specyficznych dla mojej gry.

- Niezmienniki z DSL są sprawdzane po każdej akcji, naruszenie wskazuje niezmiennik i powtórkę.
- Wymagania: D-10, F-3.

### US-303 Strategie generowania · M

**Zależy od:** US-301. **Odblokowuje:** US-307.

**Jako** projektant **chcę**, żeby fuzzer grał też złośliwie, **aby** znajdował błędy, na które losowe partie trafiają rzadko.

- Strategie: losowa jednostajna, losowa z preferencją rzadkich akcji, przeciągająca (unika końca gry).
- Strategię wybiera się flagą, domyślnie wszystkie po kolei.
- Wymagania: F-5.

### US-304 Minimalizacja awarii · M

**Zależy od:** US-301. **Odblokowuje:** US-307.

**Jako** projektant **chcę** dostać najkrótszą sekwencję akcji prowadzącą do błędu, **aby** szybko zrozumieć jego przyczynę.

- Każda awaria jest skracana i zapisywana jako plik powtórki, który odtwarza `rulesmith replay`.
- Wymagania: F-4.

### US-305 Raport pokrycia · S

**Zależy od:** US-301. **Odblokowuje:** nic.

**Jako** projektant **chcę** wiedzieć, które akcje nigdy nie były legalne, które karty nigdy nie zagrane, a które pola nigdy nie zajęte, **aby** znaleźć martwe elementy.

- Raport pokrycia w tekście i JSON, gotowy do włączenia do raportu z M4.
- Wymagania: F-2.

### US-306 Scenariusze kontrolne jako testy · M

**Zależy od:** US-203. **Odblokowuje:** US-414.

**Jako** projektant **chcę** zapisać krótkie sytuacje „stan, akcja, oczekiwany wynik”, **aby** pilnowały zasad jak testy regresji.

- Format scenariuszy opisany w specyfikacji DSL, w MVP pisane ręcznie, w M5 także przez tłumacza.
- `rulesmith check` i `rulesmith fuzz` uruchamiają scenariusze przed fuzzingiem.
- Wymagania: F-6, T-6.

### US-307 Zestaw zepsutych wariantów · M

**Zależy od:** US-302, US-303, US-304. **Odblokowuje:** US-414.

**Jako** opiekun **chcę** zestaw celowo zepsutych wariantów zasad, **aby** mierzyć skuteczność fuzzera.

- Co najmniej 5 wariantów z różnymi klasami błędów: zakleszczenie, partia bez końca, ujemny zasób, utrata komponentu, martwa akcja.
- Fuzzer znajduje 5 z 5 i skraca każdy do najwyżej 20 akcji.
- Wymagania: F-1, F-4. **Kryterium M3 (fuzzer).**

## M3b Boty

### US-311 Interfejs bota · S

**Zależy od:** US-203. **Odblokowuje:** US-312, US-313, US-314.

**Jako** opiekun **chcę** wspólny interfejs bota, **aby** te same boty działały w symulatorze, fuzzerze i później w grze.

- Bot dostaje wyłącznie `observation` i listę legalnych akcji. Tryb wszechwiedzący jest osobną, jawnie włączaną opcją.
- Bot z tym samym ziarnem podejmuje te same decyzje.
- Wymagania: B-5, B-6, B-7.

### US-312 Bot losowy · S

**Zależy od:** US-311. **Odblokowuje:** US-317, US-401.

**Jako** projektant **chcę** bota losowego, **aby** mieć dolny szczebel drabinki.

- Jednostajny wybór spośród legalnych akcji.
- Wymagania: B-1.

### US-313 Bot zachłanny · S

**Zależy od:** US-311. **Odblokowuje:** US-315, US-317.

**Jako** projektant **chcę** bota, który gra najlepszy ruch na jeden krok, **aby** mieć środkowy szczebel drabinki.

- Domyślna ocena wynika z punktacji w DSL, profil strategii może ją nadpisać.
- Wymagania: B-2.

### US-314 Bot MCTS dla informacji niepełnej · L

**Zależy od:** US-311. **Odblokowuje:** US-315, US-316, US-317.

**Jako** projektant **chcę** mocnego bota, który nie podgląda ukrytych kart, **aby** metryki opierały się na sensownej grze.

- Każda iteracja losuje ukryty stan zgodny z obserwacją gracza.
- Budżet w iteracjach lub w czasie.
- W trybie wszechwiedzącym służy jako górna granica.
- Wymagania: B-3, B-5.

### US-315 Profile strategii · M

**Zależy od:** US-313, US-314. **Odblokowuje:** US-405.

**Jako** projektant **chcę** zdefiniować profile, np. „długie trasy” i „dużo biletów”, **aby** sprawdzać, czy któraś strategia dominuje.

- Profil to nazwany zestaw wag oceny w pliku projektu, używany przez bota zachłannego i MCTS.
- Wymagania: B-4.

### US-316 Nim: MCTS znajduje strategię wygrywającą · S

**Zależy od:** US-314. **Odblokowuje:** nic.

**Jako** opiekun **chcę** sprawdzić MCTS na grze o znanym rozwiązaniu, **aby** ufać jego wynikom w trudniejszych grach.

- Z pozycji wygrywających w Nim MCTS wygrywa co najmniej 95% partii.
- Wymagania: B-3. **Kryterium M3 (boty).**

### US-317 Drabinka na Wsiąść do Pociągu · M

**Zależy od:** US-312, US-313, US-314. **Odblokowuje:** US-404.

**Jako** projektant **chcę** potwierdzenia, że mocniejszy bot wygrywa ze słabszym, **aby** metryka udziału umiejętności miała sens.

- MCTS wygrywa z zachłannym, a zachłanny z losowym, istotnie powyżej 50% (przedział ufności 95% powyżej 50%).
- Wymagania: B-1 – B-3. **Kryterium M3 (boty).**

---

## M4 Metryki, cele, raport

### US-401 Równoległy symulator · M

**Zależy od:** US-312. **Odblokowuje:** US-402, US-407.

**Jako** projektant **chcę** rozegrać tysiące partii na wszystkich rdzeniach, **aby** wynik był gotowy w minutach.

- `rulesmith sim` przyjmuje liczbę partii, liczbę graczy, boty na miejscach i ziarno bazowe.
- Wynik nie zależy od liczby wątków: ziarno każdej partii wynika z ziarna bazowego i jej numeru.
- Pula wątków żyje w `rs-sim`, poza rdzeniem.
- Wymagania: S-1, N-1, N-3.

### US-402 Surowe wyniki w JSONL · S

**Zależy od:** US-401. **Odblokowuje:** US-403, US-413.

**Jako** projektant **chcę** surowe wyniki w JSONL, **aby** analizować je też własnymi narzędziami.

- Jedna linia na partię, opcjonalnie z dziennikiem akcji.
- Wymagania: S-2.

### US-403 Metryki przebiegu partii · M

**Zależy od:** US-402. **Odblokowuje:** US-404, US-405, US-406, US-410.

**Jako** projektant **chcę** wiedzieć, jak długie są partie, kto wygrywa i jak wyrównane są wyniki, **aby** ocenić tempo i balans.

- Długość partii w turach i akcjach (mediana, p10–p90), wygrane według miejsca przy stole, rozkład i rozrzut punktów, zmiany lidera i moment rozstrzygnięcia.
- Wymagania: S-3.

### US-404 Metryki decyzji i umiejętności · M

**Zależy od:** US-403, US-317. **Odblokowuje:** US-414.

**Jako** projektant **chcę** wiedzieć, ile realnych decyzji ma gracz i ile znaczy umiejętność, **aby** odróżnić grę od loterii.

- Liczba legalnych akcji na decyzję, udział ruchów wymuszonych, wygrane mocniejszego bota ze słabszym.
- W Wojnie udział umiejętności jest nieodróżnialny od zera.
- Wymagania: S-3. **Kryterium M4.**

### US-405 Metryki elementów i strategii · M

**Zależy od:** US-403, US-315. **Odblokowuje:** US-414.

**Jako** projektant **chcę** zobaczyć martwe i zbyt mocne elementy oraz strategie dominujące, **aby** wiedzieć, co zmienić.

- Użycie elementów (karty, akcje, pola) i jego związek z wygraną.
- Macierz profili strategii, każdy z każdym.
- Wymagania: S-3.

### US-406 Przedziały ufności i gry syntetyczne · S

**Zależy od:** US-403. **Odblokowuje:** US-408, US-409.

**Jako** projektant **chcę** przedział ufności 95% przy każdej metryce procentowej, **aby** wiedzieć, czy różnica jest prawdziwa.

- Metryki procentowe mają przedział ufności 95%.
- Gry syntetyczne o znanej przewadze pierwszego gracza: zmierzona przewaga mieści się w przedziale.
- Wymagania: S-4.

### US-407 Przerwanie, wznowienie i postęp · S

**Zależy od:** US-401. **Odblokowuje:** US-409.

**Jako** projektant **chcę** przerwać długi przebieg i wznowić go później, **aby** nie tracić obliczeń.

- Przerwany przebieg wznawia się od miejsca przerwania z identycznym wynikiem końcowym.
- Postęp widać na żywo w terminalu.
- Wymagania: S-6.

### US-408 Porównanie wariantów · M

**Zależy od:** US-406, US-105. **Odblokowuje:** US-411.

**Jako** projektant **chcę** porównać dwie wersje zasad lub parametrów na tych samych ziarnach, **aby** wiedzieć, czy zmiana pomogła.

- Dla każdej metryki: wartości obu wariantów, różnica i jej istotność.
- Wariant można podać jako drugi plik DSL lub jako nadpisanie parametru.
- Wymagania: S-5, D-8.

### US-409 Cele jako testy · M

**Zależy od:** US-406, US-407. **Odblokowuje:** US-410.

**Jako** projektant **chcę** zapisać, jaka ma być gra, w sekcji `goals`, **aby** narzędzie pilnowało tego po każdej zmianie.

- Cele to asercje na metrykach, np. „mediana długości 40–60 tur”, „przewaga pierwszego gracza najwyżej 3 p.p.”.
- Wynik: spełniony, niespełniony albo nierozstrzygnięty, gdy przedział ufności przecina próg.
- Przy wyniku nierozstrzygniętym symulator dogrywa partie do ustawionego limitu.
- `rulesmith goals` kończy się niezerowym kodem wyjścia, gdy któryś cel jest niespełniony.
- Wymagania: G-1 – G-4, D-10.

### US-410 Raport HTML i JSON · L

**Zależy od:** US-403, US-409. **Odblokowuje:** US-411, US-412, US-414.

**Jako** projektant **chcę** jeden plik raportu, który otworzę offline i prześlę dalej, **aby** od razu widzieć, co jest zepsute.

- Samodzielny plik HTML z osadzonymi danymi i wykresami oraz plik JSON z tymi samymi danymi.
- Układ: status celów na górze, potem metryki z wykresami, tabela elementów, wyniki fuzzera z odnośnikami do powtórek.
- Każda liczba podaje źródło: przebieg, liczbę partii, ziarno i hash pliku DSL.
- Wymagania: R-1, R-2, R-5.

### US-411 Porównanie przebiegów w raporcie · M

**Zależy od:** US-410, US-408. **Odblokowuje:** nic.

**Jako** projektant **chcę** zobaczyć dwa przebiegi obok siebie, **aby** ocenić zmianę zasad jednym spojrzeniem.

- `rulesmith report` przyjmuje dwa przebiegi i pokazuje je obok siebie z różnicami.
- Raport pokazuje różnicę dla wariantu „dobierz 3 karty zamiast 2” we Wsiąść do Pociągu.
- Wymagania: R-3, S-5. **Kryterium M4.**

### US-412 Zapis wybranych partii · S

**Zależy od:** US-410. **Odblokowuje:** nic.

**Jako** projektant **chcę** przeczytać przebieg partii najkrótszej, najdłuższej, medianowej i każdej zakończonej awarią, **aby** zobaczyć, co liczby znaczą w praktyce.

- Tekstowy zapis tych partii w raporcie.
- Wymagania: R-4.

### US-413 Odtwarzalność przebiegu · S

**Zależy od:** US-402. **Odblokowuje:** US-414.

**Jako** projektant **chcę** powtórzyć dowolny przebieg jednym poleceniem, **aby** wyniki dało się sprawdzić.

- Każdy przebieg zapisuje wersję narzędzia, hash DSL, ziarna i konfigurację.
- Polecenie powtórzenia daje identyczne wyniki.
- Wymagania: N-6.

### US-414 `init` i `run` · M

**Zależy od:** US-410, US-404, US-405, US-307, US-306, US-413. **Odblokowuje:** US-501, US-505.

**Jako** projektant **chcę** założyć projekt gry i uruchomić całą pętlę jednym poleceniem, **aby** od zmiany zasady do raportu nie mijało więcej niż 10 minut.

- `rulesmith init` tworzy opis zasad, konfigurację projektu i katalog przebiegów.
- `rulesmith run` wykonuje `check`, `fuzz`, `sim`, `goals` i `report`.
- Dla Wsiąść do Pociągu (10 000 partii botów prostych i 1 000 partii MCTS) `run` trwa najwyżej 10 minut na maszynie 8-rdzeniowej.
- Wymagania: CLI, N-2. **Kryterium M4.**

---

## M5 Tłumacz

### US-501 Dostawcy modelu · M

**Zależy od:** US-414. **Odblokowuje:** US-502.

**Jako** projektant **chcę** wybrać dostawcę modelu w konfiguracji projektu, **aby** używać subskrypcji na co dzień, a API lub modelu lokalnego tam, gdzie lepiej pasują.

- Wspólny interfejs z trzema implementacjami: podproces `claude -p` (domyślny), API Anthropic, endpoint zgodny z API OpenAI (np. vLLM).
- Model, adres i nazwa zmiennej środowiskowej z kluczem w konfiguracji projektu i z flagi CLI.
- `translate` raportuje dostawcę, model, czas i liczbę wywołań, a przy API także tokeny.
- Po limicie lub błędzie dostawcy kończy się czytelnym komunikatem i zachowuje postęp.
- Jedyne połączenie sieciowe w narzędziu to wywołanie modelu, bez telemetrii.
- Wymagania: T-8, N-5, N-9.

### US-502 Tłumaczenie opisu na DSL · L

**Zależy od:** US-501. **Odblokowuje:** US-503, US-504, US-506, US-507, US-508.

**Jako** projektant **chcę** opisać zasady po polsku lub angielsku i dostać plik DSL, **aby** nie pisać DSL od zera.

- Wejście: plik z opisem zasad.
- Wyjście: plik DSL, lista przyjętych założeń, lista pytań o niejasności, scenariusze kontrolne.
- Wymagania: T-1, T-2.

### US-503 Pętla poprawek · S

**Zależy od:** US-502. **Odblokowuje:** US-509.

**Jako** projektant **chcę**, żeby tłumacz sam poprawiał błędy parsera i walidacji, **aby** dostać DSL, który przechodzi `check`.

- Komunikaty błędów w JSON (D-7) wracają do modelu, domyślnie do 3 prób.
- Po wyczerpaniu prób narzędzie pokazuje ostatnią wersję i błędy.
- Wymagania: T-3, D-7.

### US-504 Pytania zamiast zgadywania · M

**Zależy od:** US-502. **Odblokowuje:** US-509.

**Jako** projektant **chcę**, żeby tłumacz pytał o niejasności, **aby** symulacje nie badały gry, której nie wymyśliłem.

- Pytania trafiają do pliku, na który projektant odpowiada, po czym `translate` uwzględnia odpowiedzi.
- Nierozstrzygnięta niejasność dostaje w DSL jawny znacznik założenia, widoczny w `check` i w raporcie.
- Wymagania: T-4.

### US-505 Odczyt zwrotny `explain` · M

**Zależy od:** US-414. **Odblokowuje:** US-511.

**Jako** projektant **chcę** przeczytać zasady z DSL zwykłym językiem, **aby** sprawdzić, czy narzędzie zrozumiało grę tak jak ja.

- `rulesmith explain` generuje streszczenie z AST, z szablonów, bez udziału modelu.
- Wymagania: T-5.

### US-506 Zatwierdzanie scenariuszy kontrolnych · S

**Zależy od:** US-502. **Odblokowuje:** US-510.

**Jako** projektant **chcę** zatwierdzić scenariusze z tłumacza, **aby** stały się testami regresji zasad.

- 10–30 scenariuszy „stan, akcja, oczekiwany wynik” w formacie z US-306.
- Zatwierdzone scenariusze trafiają do projektu i są uruchamiane przez `check`.
- Wymagania: T-6, F-6.

### US-507 Minimalna edycja istniejącego DSL · M

**Zależy od:** US-502. **Odblokowuje:** US-511.

**Jako** projektant **chcę**, żeby przy zmianie zasad tłumacz edytował istniejący DSL i pokazywał diff, **aby** nie tracić ręcznych poprawek.

- Wejście: zmieniony opis i istniejący DSL. Wyjście: minimalna zmiana i diff.
- Ręczne edycje DSL są zachowane, bo DSL jest źródłem prawdy, a opis materiałem wejściowym.
- Wymagania: T-7, T-9.

### US-508 Cele i profile ze słów · S

**Zależy od:** US-502. **Odblokowuje:** US-511.

**Jako** projektant **chcę** zapisać cele i strategie słowami, **aby** tłumacz zamienił je na asercje i profile.

- Cele słowne trafiają do sekcji `goals` jako asercje na metrykach.
- Tłumacz może proponować profile strategii do zatwierdzenia.
- Wymagania: G-5, B-4.

### US-509 Wersjonowany prompt i eval · M

**Zależy od:** US-503, US-504. **Odblokowuje:** US-510.

**Jako** opiekun **chcę** prompt w repo i eval na korpusie, **aby** zmiana promptu lub modelu miała wynik liczbowy.

- Prompt zawiera specyfikację DSL i przykłady z korpusu, jest wersjonowany w repo.
- Eval: opis z korpusu, DSL, test różnicowy lub porównanie wyników, scenariusze kontrolne.
- Eval uruchamia się na każdym dostawcy z US-501, wyniki zapisują się do porównania.
- Wymagania: T-10, decyzja 2.

### US-510 Wsiąść do Pociągu z opisu słownego · M

**Zależy od:** US-509, US-506. **Odblokowuje:** US-511.

**Jako** projektant **chcę** dostać z opisu słownego Wsiąść do Pociągu poprawny DSL, **aby** wiedzieć, że tłumacz radzi sobie z prawdziwą grą.

- DSL z tłumacza przechodzi test różnicowy z M2 po najwyżej 3 rundach pytań i poprawek.
- Wymagania: T-1 – T-7. **Kryterium M5.**

### US-511 Pełna pętla MVP · M

**Zależy od:** US-510, US-505, US-507, US-508. **Odblokowuje:** US-601, US-605.

**Jako** projektant **chcę** przejść całą pętlę na Wsiąść do Pociągu, **aby** MVP było gotowe do pracy nad moją grą.

- Opis słowny, `translate` z pytaniami, zatwierdzone scenariusze, `run` (check, fuzz, sim, goals, report), zmiana zasady i porównanie z poprzednim wariantem.
- Od zmiany zasady do raportu mniej niż 10 minut.
- Wymagania: Użytkownicy i scenariusze, N-2. **Gotowość MVP.**

---

## Etap 2: prototyp i ludzie

Stories ramowe, do doprecyzowania przed startem etapu.

### US-601 Silnik w przeglądarce

**Zależy od:** US-511. **Odblokowuje:** US-602.

**Jako** tester **chcę** zagrać w prototyp z linku, bez instalacji, **aby** sprawdzić grę zanim powstanie wersja papierowa.

- Silnik w WASM, ten sam hash stanu co natywnie (N-1).

### US-602 Interfejs generowany z DSL

**Zależy od:** US-601. **Odblokowuje:** US-603.

**Jako** projektant **chcę**, żeby interfejs prototypu powstawał z DSL, **aby** nie budować go ręcznie dla każdej gry.

- Strefy, karty i plansza-graf wyświetlane na podstawie modelu gry, bez grafiki gry.

### US-603 Partia przy jednym ekranie i online

**Zależy od:** US-602. **Odblokowuje:** US-604.

**Jako** tester **chcę** zagrać z innymi przy jednym ekranie albo przez link, **aby** testować z ludźmi, których nie ma obok.

### US-604 Logi ludzi w metrykach

**Zależy od:** US-603. **Odblokowuje:** US-704.

**Jako** projektant **chcę**, żeby partie ludzi trafiały do tych samych metryk co boty, **aby** sprawdzić, czy boty grają podobnie do ludzi.

- Logi w formacie symulatora, porównanie ludzi z botami w raporcie.

### US-605 Automat wroga

**Zależy od:** US-511. **Odblokowuje:** US-606.

**Jako** projektant gier kooperacyjnych **chcę** akcje systemu sterowane talią lub regułą, **aby** modelować przeciwnika bez gracza.

### US-606 Pandemic w korpusie

**Zależy od:** US-605. **Odblokowuje:** US-701, US-706.

**Jako** opiekun **chcę** Pandemic (bazowy) w DSL, **aby** sprawdzić kooperację, automat wroga i strojenie trudności.

## Etap 3: narzędzie dla projektanta

### US-701 Strojenie parametrów

**Zależy od:** US-606. **Odblokowuje:** US-702.

**Jako** projektant **chcę**, żeby narzędzie samo szukało wartości parametrów, przy których cele przechodzą, **aby** nie zgadywać liczb ręcznie.

### US-702 Mutacje zasad

**Zależy od:** US-701. **Odblokowuje:** US-703.

**Jako** projektant **chcę** biblioteki mechanik jako klocków DSL i wariantów ocenianych tymi samymi metrykami, **aby** szybko porównywać pomysły.

### US-703 Współprojektant LLM

**Zależy od:** US-702. **Odblokowuje:** nic.

**Jako** projektant **chcę**, żeby model proponował mechaniki w DSL na podstawie tematu i celów, **aby** dostawać pomysły już sprawdzone symulacją.

- Każda propozycja przechodzi symulację przed pokazaniem.

### US-704 Interfejs webowy

**Zależy od:** US-604. **Odblokowuje:** US-801.

**Jako** projektant nietechniczny **chcę** edytować opis, uruchamiać przebiegi i czytać raport w przeglądarce, **aby** nie używać terminala ani DSL.

- Polski interfejs (decyzja 4).

### US-705 Terraformacja Marsa w korpusie

**Zależy od:** US-706. **Odblokowuje:** US-707.

**Jako** opiekun **chcę** Terraformację Marsa w DSL, **aby** sprawdzić setki unikalnych kart, efekty i wyzwalacze oraz balans korporacji.

- Wyrocznią różnicową może być otwarta implementacja online.

### US-706 Rejestr funkcji w Ruście

**Zależy od:** US-606. **Odblokowuje:** US-705.

**Jako** projektant **chcę** nazwanych funkcji w Ruście dla efektów, których DSL nie wyraża, **aby** złożone karty nie blokowały pracy.

- Każda funkcja ma test, zachowuje determinizm i build do WASM (decyzja 3).

### US-707 Brass i Slay the Spire w korpusie

**Zależy od:** US-705. **Odblokowuje:** US-801.

**Jako** opiekun **chcę** gier z ciężką ekonomią i kooperacyjnym deckbuildingiem, **aby** poszerzać zakres DSL.

## Etap 4: gra cyfrowa

### US-801 Pakiet eksportu

**Zależy od:** US-707, US-704. **Odblokowuje:** US-802, US-803, US-804.

**Jako** programista gry **chcę** pakiet z DSL, danymi, silnikiem jako biblioteką natywną i WASM oraz szablonem klienta, **aby** zbudować grę bez pisania logiki od zera.

### US-802 Klient do dystrybucji

**Zależy od:** US-801. **Odblokowuje:** US-805.

**Jako** programista gry **chcę** klienta webowego z etapu 2 opakowanego w Tauri, **aby** wydać grę na Steamie (decyzja 7).

### US-803 Serwer multiplayer

**Zależy od:** US-801. **Odblokowuje:** US-805.

**Jako** programista gry **chcę** serwera, który jest sędzią na tym samym silniku, **aby** gra online miała te same zasady co narzędzie.

- Dziennik akcji jako protokół.

### US-804 Przeciwnicy AI

**Zależy od:** US-801. **Odblokowuje:** US-805.

**Jako** gracz gry cyfrowej **chcę** przeciwników AI na kilku poziomach trudności, **aby** grać bez innych ludzi.

- Boty z drabinki z limitem czasu na ruch.

### US-805 Własna gra autora

**Zależy od:** US-802, US-803, US-804. **Odblokowuje:** nic.

**Jako** autor **chcę** wydać własną grę na Rulesmith, **aby** sprawdzić całą ścieżkę od opisu zasad do gry cyfrowej.

- Wybór gry po M4 według kryteriów z PRD.
