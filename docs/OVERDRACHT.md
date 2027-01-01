# Genesis overdragen en hervatten

## Waar we gestopt zijn

Het speelbare uitgangspunt is **Genesis v0.1.0-alpha.2** in de Windows-app. De ontwikkeling is op verzoek gepauzeerd na de eerste geslaagde combinatie van marktkeuze, rotondeverkeer en toegewezen parkeervakken. Alpha 3 is nog niet uitgebracht. De onderstaande teststad is programmatisch opgebouwd en heeft geen speelbaar rotondegereedschap.

| Onderdeel | Vindplaats |
| --- | --- |
| Bedoelde eigen GitHub-repository | [VandenOstende/Genesis](https://github.com/VandenOstende/Genesis), privé, standaardbranch `main` |
| Lokale checkout | `Documents\Codex\Citybound`, branch `modern-ui` |
| Oorspronkelijke basis | `817de551d2bc96c90d0b7c74af4872454f42b44c`, 1.140 commits inclusief deze basis |
| Ingang voor spelers | `Start-Genesis-Latest.cmd`, lokaal gebouwd met `target/genesis-desktop-app-v7/Genesis.exe` |
| Speelbare runtime | `target/manager-runtime-v12-genesis-alpha-2` met `citybound-save-schema-12-mobility-grade-separated` |
| Geïsoleerde experimenten | [P5-bronpatch](experiments/p5-roundabout.patch) en [technisch testverslag](ROUNDABOUT-INTEGRATION.md) |
| Lokale kandidaat | `target/roundabout-runtime-candidate` met `citybound-save-schema-13-roundabout-clock-demand-candidate` |
| Overige ontwikkeling | [Roadmap](../ROADMAP.md), [buildinstructies](../RUST-MIGRATION.md), [desktophost](../repo_scripts/desktop-shell/README.md) |

De mappen onder `target` staan alleen lokaal. De patch bevat de verschillen voor 13 Rust-bestanden ten opzichte van de bijgeleverde Alpha 2-bron. De patch is op een tijdelijke Git-index toegepast en de resulterende Git-tree is vergeleken met de bronbestanden van de kandidaat. Pas hem alleen in een afzonderlijke ontwikkelkopie toe. Op de originele werkcomputer is de kandidaat al aanwezig.

## Wat de laatste proef werkelijk deed

1. De fixture in `cb_simulation/src/transport/transport_planning/roundabout_runtime_candidate_tests.rs` maakt een unieke tijdelijke mmap-stad met vier armen. De echte planner bouwt een graaf met 28 interne rijstroken en acht gewone aansluitingen. Het testproces gebruikt een eigen opslagmap en een dynamische lokale poort.
2. De proef koppelt vier gebouwen aan gewone rijstroken. Een gezin en een bakkerij zijn de afnemers, een supermarkt en een molen de leveranciers. De twee parkeerterreinen volgen de geometrie van de uitgaande wegen. De parkeeradministratie projecteert hun aansluitingen op de rijstroken, in deze proef op ongeveer 42 meter.
3. De eerdere proef schreef de taak en de leverancier vooraf voor. De nieuwe `Shortage`-handler zet alleen de voorraad boodschappen en meel op −25 en roept op tick 50000 de normale `Household::update_core` aan. De behoeften, marktzoekopdracht, offertebeoordeling, keuze, transactie en rit verlopen via de economische code. Er was één passende leverancier per product. Vrije concurrentie tussen meerdere leveranciers en spontaan verbruik over langere tijd zijn nog onbewezen.
4. In `economy/households/household_kinds/bakery/mod.rs` mag ook de bakkerij parkeren. Dit geldt nog niet automatisch voor alle bedrijven. `TripID` identificeert de reis. `VehicleID(TripOwner)` identificeert de eigenaar en het lid. `BayID` onderscheidt terrein, generatie en vak. De test leest de werkelijke parkeeradministratie via een alleen voor tests beschikbare kopie in `parking_occupancy/mod.rs`.
5. In `transport/roundabout_epoch/mod.rs` vraagt de coördinator via `Temporal` elke 32 ticks een meting aan voor de volgende tick. Hij beslist pas nadat alle 36 bijbehorende metingen binnen zijn. De rondrijdende auto heeft voorrang. Bij gelijke geschiktheid verschuift het startpunt voor de volgende toelating. De gewone route bepaalt doorrijden of afslaan. Voorlopig mag één auto tegelijk circuleren.
6. De rijstroken in `transport/microtraffic/mod.rs` bevestigen de overdrachten en bewaren de ontvangstbewijzen. Bij een wachtende tweede auto aan de stoplijn en een circulerende auto sluit de proef de actorwereld, opent dezelfde mmap opnieuw en vergelijkt de ritten, voertuigen en reserveringen. Na aankomst controleert ze per voertuig de bezetting van het eigen vak, de taak bij de leverancier, precies één succes en lege rijstroken en overdrachtsregisters.
7. De volledige suite bevestigde in deze uitvoering de gezinsrit `F_3.1@0` op tick 50747 en de bakkerijrit `F_2.1@0` op tick 51267. De taken gingen over naar `StartedAt`. Identificaties en ticks kunnen per uitvoering variëren. Eerdere scenario’s in dezelfde test controleren de volledige U-bocht, verouderde berichten, vier gelijktijdige armen en herstel na één weggevallen bevestiging bij 35/36.

## Zo herhaal je de controle

Controleer eerst de procesargumenten van Genesis en Citybound en de alleen-lezen managerstatus op `http://127.0.0.18:1261/api/status`. Een onbereikbare manager bewijst op zichzelf geen inactiviteit. Voer geen zware build uit bij een actieve speler. De oude verificatie op `127.0.0.68` hoort bij een afzonderlijke fixture. Laat die met rust. Open geen bestaande speelstad voor tests.

Vanuit de projectmap met de lokale Windows-toolchain. Voor een nieuwe checkout eerst de ontwikkelomgeving volgens de builddocumentatie installeren. De opdracht met `--offline` vereist een gevulde Cargo-cache. Gebruik na het committen op een verse machine de volgende stappen om de kandidaat terug te maken. Kies een ongebruikte map buiten de speelbare checkout.

```powershell
git worktree add --detach ../Genesis-P5 HEAD
git -C ../Genesis-P5 apply --check docs/experiments/p5-roundabout.patch
if ($LASTEXITCODE -ne 0) { throw 'Controleer de basisversie' }
git -C ../Genesis-P5 apply --whitespace=nowarn docs/experiments/p5-roundabout.patch
```

Op GameStation gebruikt de volgende proef de bestaande kandidaat. Gebruik voor een nieuwe worktree als waarde van `$candidate` het volledige pad naar die worktree. De uitvoer van de build blijft gescheiden van de speelbare runtime.

```powershell
$root = $PWD.Path
$candidate = Join-Path $root 'target/roundabout-runtime-candidate'
$build = Join-Path $root 'target/roundabout-runtime-candidate-build'
$env:CARGO_HOME = "$root/.rust-tools/cargo"
$env:RUSTUP_HOME = "$root/.rust-tools/rustup"
$env:RUSTUP_TOOLCHAIN = 'stable-x86_64-pc-windows-gnu'
$bin = "$root/.rust-tools/mingw/mingw64/bin"
$env:PATH = "$env:CARGO_HOME/bin;$bin;$env:PATH"
$env:CC = "$root/.rust-tools/cc-mingw.cmd"
$env:AR = "$bin/ar.exe"
$env:CITYBOUND_ROUNDABOUT_TEST_MMAP_ROOT = $candidate
$env:CITYBOUND_TRAFFIC_DEMAND_TRACE = '1'
Push-Location $candidate
try {
    cargo test --locked --offline --release --jobs 2 --target-dir $build -p cb_simulation --lib runtime_candidate_tests -- --nocapture
    if ($LASTEXITCODE -ne 0) { throw 'Gerichte test mislukt' }
    cargo test --locked --offline --release --jobs 2 --target-dir $build -p cb_simulation --lib -- --nocapture
    if ($LASTEXITCODE -ne 0) { throw 'Native suite mislukt' }
} finally {
    Pop-Location
}
$tests = git ls-files 'repo_scripts/*.test.js'
node --test @tests
```

Laatste resultaten op GameStation: 1/1 gerichte proef, 65/65 native tests in 24,68 seconden en 69/69 JavaScript-tests. De volledige native proef draaide rechtstreeks met de door Cargo gebouwde test-exe en `--nocapture`. SHA-256 van die exe was `4082D9160746E78FAA3A48E412E7AA65BBC774247030F884CF6C8614073BAEFC`. De lokale bewijsbestanden heten `native-market-parking.log` en `native-market-parking-full-suite.log`. Zoek op `DEMAND|request`, `PARK|plan`, `PARK|inject`, `PARK|arrive`, `DEMAND|finish` en `household demand`. De logs, exe en teststeden horen buiten Git.

## Eerstvolgende werkzaamheden

- [ ] **Economie en tijd.** Laat de gewone `Time::progress` met echte wake-ups en voorraadverbruik de eerste aankoop starten. Test meerdere aanbieders per product, een onbereikbare aanbieder, een gesloten winkel, verschillende snelheden en gebundelde ticks. Nu zendt de proef de normale Temporal-berichten één voor één uit en schakelt ze de waarnemer expliciet in.
- [ ] **Parkeren.** Heropen ook na het parkeren. Controleer terugreis met dezelfde auto en een nieuwe rit, vrijgave van het oude vak pas bij bevestigde invoeging, volle terreinen, annulering, ontbrekende route en laatste loopafstand. Breid daarna per bedrijfstype uit.
- [ ] **Drukte.** Test meerdere auto’s op één arm, langdurig aanbod op alle armen en een geblokkeerde afrit. Meet wachttijden en kosten van de 36 metingen. Laat pas meerdere auto’s tegelijk circuleren als de geometrische afstanden en conflicten aantoonbaar veilig zijn.
- [ ] **Sloop.** Combineer in `cb_simulation/src/planning/mod.rs` de parkeer- en rotondecontrole vóór de planwijziging. Controleer ook alle verbonden buren via `transport/construction/mod.rs`. Houd nieuwe instroom tegen, laat bezette of onvolledige overdrachten eerst aflopen en wacht op alle `action_done`-berichten. Test een oude sloopopdracht na herbouw, een herstart en gecombineerde parkeerwijzigingen.
- [ ] **Bouwtool.** Maak de registratie van de waarnemer onderdeel van de echte aanleg. Voeg voorvertoning, geldigheidscontrole, bevestigen, annuleren, ongedaan maken en verwijderen toe. Neem bewezen wijzigingen gericht over op de actuele hoofdbron. Kopieer de kandidaat niet over de speelbare map.
- [ ] **Alpha 3.** Behoud schema 12 met exact de Alpha 2-runtime. Geef een incompatibele release een eigen schema en test de routering met wegwerpsteden. Controleer via `Start-Genesis-Latest.cmd` en de zelfstandige Windows-app de aanleg, verkeer, parkeren, sloop, opslaan, afsluiten en hervatten. Maak echte screenshots per speelbare stap. De huidige proef heeft geen nieuwe Windows-interface opgeleverd.
- [ ] **Daarna.** Volg de overige punten uit de roadmap, waaronder OV, schaalbaarheid, complexere kruispunten, wegzelfkruisingen en gebogen bruggen en tunnels. Hervat de geparkeerde P3-proef alleen met een ontwerp waarbij een naderende auto echt stopt en daarna doorrijdt.

## GitHub en licentie

De bestaande remote `origin` wijst naar het oorspronkelijke Citybound. Gebruik voor de eigen bestemming uitsluitend `https://github.com/VandenOstende/Genesis.git` en controleer vóór verzending de branch en rechten. De lokale geschiedenis is volledig opgehaald. Bewaar die met de oorspronkelijke auteurscredits, `LICENSE.txt`, `COPYRIGHT.md` en de third-party notices. Houd de repository privé tot de eigenaar anders beslist. Maak één gecontroleerde commit van de bedoelde bron en documentatie. Controleer `git diff --cached --stat` en `git status --short`. Vermijd algemeen toevoegen, geforceerd pushen, gebruikerssteden, privéafspraken, sleutels, lokale profielen, logs en buildproducten. Dit document voert geen publicatie uit.
