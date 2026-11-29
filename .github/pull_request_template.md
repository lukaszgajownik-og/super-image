<!--
Tytuł: `US-xxx: short description in English`.
PR kamienia do `main`: tytuł `Mx: ...`, opisem jest raport `docs/reports/Mx.md`,
a sekcje poniżej wypełnia się dla całego kamienia (lista stories, kryterium kamienia).
Zasady pracy: CLAUDE.md i docs/process.md.
-->

## Story

<!-- US-xxx i tytuł z docs/user-stories.md. PR kamienia: kamień i lista jego stories. -->

## Wymagania

Refs: <!-- identyfikatory z PRD, np. E-2, N-1 -->

## Kryteria akceptacji

<!-- Każde kryterium z docs/user-stories.md ma co najmniej jeden test oznaczony identyfikatorem story. -->

| Kryterium | Test(y) | Wynik |
|---|---|---|
| | | |

## Bramka jakości

```
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo build -p rs-dsl -p rs-engine -p rs-bots --target wasm32-unknown-unknown
```

- [ ] Cztery polecenia bramki przechodzą lokalnie
- [ ] `Cargo.lock` jest aktualny (`cargo metadata --locked --format-version 1 > /dev/null`)
- [ ] CI zielone na Linuksie, macOS i Windowsie
- [ ] Zmiana DSL (jeśli jest): `docs/dsl-spec.md`, przykład w `games/` i test w tej gałęzi
- [ ] Brak zmian w `reference/` albo jest zgoda człowieka (link)

## Odstępstwa

<!-- Odstępstwa od story, PRD, docs/dsl-spec.md lub briefu UX, każde z powodem. „Brak”, jeśli nie ma. -->

## Otwarte pytania i ryzyka

<!-- Dla kolejnych stories i dla recenzenta. -->
