# Genesis: wat nog moet gebeuren

Het ontwerp en de grenzen van rotondes staan in [ROUNDABOUT-INTEGRATION.md](ROUNDABOUT-INTEGRATION.md). De volledige planning staat in de [roadmap](../ROADMAP.md).

## Fouten en vereenvoudigingen

- [ ] **Bouwen tijdens pauze is onzichtbaar.** Wat je bouwt terwijl het spel stilstaat, verschijnt pas als de tijd weer loopt. Dit gebeurt ook in Alpha 2.
  - Oorzaak: `Construction` in `cb_planning/src/construction/mod.rs` zet bouwopdrachten in een wachtrij en voert die alleen uit in `tick`. Bij snelheid 0 zijn er geen ticks.
  - Nodig: de wachtrij ook tijdens pauze verwerken, zonder de klok of het verkeer te laten lopen. Houd de volgorde van de bouwgroepen en het wachten op `action_done` in stand.
  - Test: bouw en sloop een weg, een rotonde en een parkeerterrein tijdens pauze. Controleer dat ze meteen zichtbaar zijn en dat de kloktijd gelijk blijft.
- [ ] **Het laatste stuk te voet ontbreekt.** Een auto rijdt tot de inrit van het parkeerterrein en staat daarna in het vak. De rit van de inrit naar het vak en de wandeling naar de bestemming worden niet gesimuleerd of getoond.
  - Code: `cb_simulation/src/parking_occupancy/mod.rs`. Het ticket bewaart de inrit (`access`) en de echte bestemming (`logical_destination`) al. Echte looproutes staan in `cb_simulation/src/transport/active_routing.rs` en `active_mobility`.
  - Houd rekening met een auto die elders is achtergebleven: die begint nu bij de bewoner zelf (`fetched`).
  - De reistijd waarmee een huishouden een aanbieder kiest, telt parkeren en lopen ook niet mee (`TripCostEstimator` in `cb_simulation/src/economy/market/mod.rs`).

## Uitbreidingen

- [ ] **Openbaar vervoer uitbreiden.** Buslijnen werken. Nog niet mogelijk: overstappen, de weg oversteken naar een halte, dienstregelingen, remises en busbanen. Daarna komen trams en treinen. Zie [PUBLIC-TRANSPORT.md](../PUBLIC-TRANSPORT.md).
  - Kruisend verkeer kan de achterkant van een bus even over het hoofd zien als de voorkant het kruispunt al af is.
- [ ] **Complexere kruispunten.** Wegen mogen zichzelf kruisen en scherpe kruispunten werken. Nog open: een strook gras tussen afslagstroken bij heel scherpe bochten, grotere kruispunten met meer rijstroken en rotondes met meer dan één rijstrook. Wegen met twee rijstroken per richting komen nu samen op een ring met één rijstrook.
  - Code: `intersection_connections.rs` en `roundabout.rs` in `cb_simulation/src/transport/transport_planning/`.
- [ ] **Grote steden en lang spelen.** De stadstests gebruiken kleine steden van hoogstens anderhalve speldag. Meet de snelheid, het geheugengebruik en de stabiliteit van een grote stad over langere tijd.
  - **Status onbekend:** er is geen meting gevonden. Het is dus niet bekend waar de grens nu ligt.

## Nog uitzoeken

- [ ] **Verouderde speltests.** `bulldozer-e2e.js`, `bulldozer-landuse-e2e.js` en `city-manager-e2e.js` wachten op de verdwenen knop `#planning`. `real-parking-trip-e2e.js` verwacht dat alleen gezinnen parkeren. `road-material-e2e.js` en `city-manager-direct-e2e.js` zijn ook verouderd. Herschrijf ze of haal ze weg.
- [ ] **Steden van schema 10 en 11.** **Status onbekend.** De startbestanden verwijzen alleen naar runtimes voor schema 4, 8, 12, 13 en 14. De runtimes voor 10 en 11 staan nog in de oude back-upmap, maar niet in deze map. Zulke steden zijn dus niet te openen, terwijl de README zegt van wel. Ga na of er nog zulke steden zijn. Neem dan de runtimes over en voeg `GENESIS_COMPAT_RUNTIME10` en `GENESIS_COMPAT_RUNTIME11` toe aan de startbestanden. Pas anders de README aan. Ruim de back-upmap niet op voordat dit is beslist.

De overige open punten, zoals verkeersafstemming en bevolkingscijfers, staan in de [roadmap](../ROADMAP.md).

## Werkregels

**Voor je bouwt of test**

- Controleer of er iemand speelt: bekijk de lopende processen van Genesis en `http://127.0.0.18:1261/api/status`. Een manager die niet antwoordt, bewijst niet dat er niemand speelt. Start geen zware build tijdens het spelen.
- Open nooit een bestaande speelstad voor een test. Gebruik wegwerpsteden met een eigen map en poort.
- Ontwikkel in een aparte werkmap (`git worktree`), met een eigen map voor de build. Neem alleen bewezen wijzigingen gericht over en kopieer nooit een hele werkmap over de speelbare map.

**Opgeslagen steden en versies**

- Geef een versie met een andere opslagindeling een eigen schema en een eigen runtime. Oude steden blijven openen in hun eigen runtime. Pas de schemamarkering van een stad nooit met de hand aan.
- Zet elke nieuwe build met `repo_scripts/package-runtime.js` in een nieuwe map onder `target` en laat daarna pas de startbestanden ernaar verwijzen.
- Controleer een speelbare versie via `Start-Genesis-Latest.cmd` en de Windows-app: bouwen, verkeer, parkeren, slopen, opslaan, afsluiten en hervatten. Maak echte schermafbeeldingen.

**GitHub en licentie**

- Gebruik alleen `https://github.com/VandenOstende/Genesis.git`. De repository blijft privé tot de eigenaar anders beslist. Controleer voor het verzenden de branch en de rechten.
- Bekijk voor elke commit `git status --short` en `git diff --cached --stat`. Voeg bestanden gericht toe en push nooit geforceerd.
- Houd steden van spelers, privéafspraken, sleutels, lokale profielen, logs en buildproducten buiten Git.
- Bewaar de Git-geschiedenis, `LICENSE.txt`, `COPYRIGHT.md` en de licenties van derden.

## Tests draaien

Installeer op een nieuwe computer eerst de ontwikkelomgeving volgens [RUST-MIGRATION.md](../RUST-MIGRATION.md) en de [uitleg van de Windows-app](../repo_scripts/desktop-shell/README.md). `--offline` werkt alleen met een gevulde Cargo-cache. Vul bij `$root` de hoofdmap in, want daar staan de hulpmiddelen. Voer de rest uit vanuit je werkmap.

```powershell
$root = 'C:\pad\naar\Genesis'
$env:CARGO_HOME = "$root/.rust-tools/cargo"
$env:RUSTUP_HOME = "$root/.rust-tools/rustup"
$env:RUSTUP_TOOLCHAIN = 'stable-x86_64-pc-windows-gnu'
$bin = "$root/.rust-tools/mingw/mingw64/bin"
$env:PATH = "$env:CARGO_HOME/bin;$bin;$env:PATH"
$env:CC = "$root/.rust-tools/cc-mingw.cmd"
$env:AR = "$bin/ar.exe"
cargo test --locked --offline --release --jobs 2 --target-dir "$root/target/test-build" -p cb_simulation --lib
$tests = git ls-files 'repo_scripts/*.test.js'
node --test @tests
```
