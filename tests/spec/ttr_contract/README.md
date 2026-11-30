# Skrypty kontraktu Wsiąść do Pociągu

Niezależny odczyt kontraktu z `docs/games/ticket-to-ride.md` w Pythonie, którym policzono wektory kontrolne z części 5 tego dokumentu.

```sh
python3 -I tests/spec/ttr_contract/ttr_contract.py "$PWD"
```

**Sesja US-202 (implementacja referencyjna) nie czyta tego katalogu.** Implementacja referencyjna ma powstać tylko z opisu zasad i danych, żeby błędy się nie pokrywały. Ten sam zakaz dotyczy `crates/rs-engine`, `crates/rs-dsl` i `games/ticket-to-ride`.

Zmiana danych gry wymaga w jednej gałęzi: zmiany `docs/games/ticket-to-ride.data.json`, sum kontrolnych `checks`, wektorów w części 5 opisu i ponownego uruchomienia tych skryptów.
