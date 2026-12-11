# eigen email app

Een eigen email programma/app in eigen styl

## Over deze map
- Aangemaakt op 2026-10-22 via het Overzicht (`~/overzicht`, machine ai-ubuntu). Het project staat in
  de catalogus; de archivaris vult de beschrijving, diensten en links later aan op basis van wat hier staat.
- Houd deze CLAUDE.md bij: wat het project doet, hoe het draait, waar het staat en wat er nog open is.
- Staat onder Syncthing (PC ↔ NAS ↔ laptop); virtualenvs en `node_modules` worden genegeerd.
- **Openbare repository** https://github.com/roppunt/pro-art-mail. Geen wachtwoorden, IP-adressen, **volledige mailadressen van de winkel** (spammers lezen GitHub uit; in tests opbouwen uit `EIGEN_DOMEINEN`) of winkelgegevens in git:
  die horen in `lokaal/` (gitignored). De Stop-hook `~/.claude/auto-sync.sh` commit automatisch na elke beurt (pusht niet). Per afgeronde stap: auto-sync-commits
  samenvoegen (`git reset --soft origin/main` + nette commit), scannen op IP-adressen/sleutels, dan `git push` (gh is gekoppeld via `gh auth setup-git`).

## Besluiten tot nu toe (2026-10-22)
- **Voor de winkel**, niet voor Robert privé. De winkel heeft een **eigen mailserver** (geen Gmail) → IMAP/SMTP.
- **Gebruikt op de computers in de winkel.**
- "Eigen stijl" = vooral **uiterlijk** (rustig, overzichtelijk, eigen kleuren/indeling). Geen AI-sortering in v1.
- **Eerste versie:** lezen, zoeken en beantwoorden. Extra's (bijlagen, mappen beheren, meerdere accounts) daarna.
- De mail blijft op de mailserver; de app is een "venster" erop. Gaat de app stuk, dan is er geen mail kwijt.

## Mailserver
- `mail.pro-art.nl`: IMAP 993 (SSL), SMTP 465 (SSL), inloggen met mailadres + wachtwoord. Meerdere adressen → meerdere accounts.
- Winkelsituatie, pc's, netwerk en hoster-details: **`lokaal/WINKEL.md`** (niet in git, repository is openbaar):

@lokaal/WINKEL.md

## Aanpak (akkoord Robert 2026-10-22)
- **Losse desktop-app per pc, gebouwd met Tauri** (Windows + Linux uit één code, klein en licht). Praat rechtstreeks met
  `mail.pro-art.nl` via IMAP/SMTP; geen eigen server. Mappen en gelezen/ongelezen staan op de server, dus alle pc's lopen gelijk.
- Op **alle vijf** de winkel-pc's (4× Windows, 1× Zorin). Hoofdgebruik: de kantoor-pc (Acer XC-840, **8 GB RAM**).
- Lokale cache per pc (SQLite) voor snel bladeren/zoeken in grote mappen (postvak IN ~27.000 berichten).
- Wachtwoorden in de opslag van het OS (Windows Referentiebeheer / Linux-sleutelbos), niet in een bestand.
- **Automatische updates** + Windows-builds via een GitHub-repository onder `roppunt` (GitHub Actions).
- eM Client blijft naast de nieuwe app werken tot de overstap rond is.

## Nog open
- **Uiterlijk: alle drie de ontwerpen worden thema's in de app; de gebruiker kiest zelf** (besluit Robert 2026-10-22). Canvas https://claude.ai/artifact/WwjHqQ7Ck7YUfRf44egvb7 :
  A rustig en vertrouwd (licht, 3 kolommen, blauw), B groot en eenvoudig (grote letters/knoppen, 2 kolommen, oranje),
  C atelier (donker, verfkleuren). De knop "Opbergen in <maand>" uit de ontwerpen vervalt (er zijn geen maandmappen).

## Besluiten voor stap 4 (Robert, 2026-10-22)
- **Archiveren** → `Archives.<jaar van de mail>` (map zo nodig aanmaken), zoals het tot 2022 ging.
- **Verzonden** opslaan in `Sent Messages` (in gebruik t/m vandaag; `Sent` laatst 2026-09-28). Prullenbak = `Trash`
  (`Deleted Messages` sinds 2022 ongebruikt).
- **Dubbele mappen laten zoals ze zijn** (geen risico voor eM Client/telefoons).
- **Ondertekening:** Robert overlegt nog. Voorlopig: kiezen bij elke mail uit een lijstje (beheren in Instellingen).

## Code en bouwen (stap 1 gebouwd 2026-10-22)
- **Tauri 2 + SvelteKit (Svelte 5, TypeScript, SPA)**. Identifier `nl.pro-art.mail`, productnaam "Pro-Art Mail".
- Rust (`src-tauri/src/`):
  - `account.rs` — **meerdere accounts** in `accounts.json` (app-configmap; overstap van v1 `account.json` automatisch):
    adres, afzendernaam, IMAP/SMTP-host+poort, `verzonden_map` (pro-art.nl: `Sent Messages`). Standaarden per domein in
    `Account::standaard` (pro-art.nl → mail.pro-art.nl, gmail.com → imap/smtp.gmail.com, anders mail.<domein>).
    Wachtwoorden via crate `keyring` 4 (dienst `pro-art-mail`). Ook `ondertekeningen.json` (gedeeld door alle accounts).
  - `imap.rs` — `async-imap` + `tokio-rustls` (ring, webpki-roots). Berichten altijd met `BODY.PEEK`; gelezen markeren
    gaat expliciet (`markeer`). Achtergrondverbinding opent mappen met EXAMINE, de gebruikersverbinding met SELECT.
    Schrijven: `markeer`, `markeer_beantwoord`, `verplaats` (UID MOVE, anders COPY+EXPUNGE), `zorg_map` (CREATE),
    `bewaar_in` (APPEND), `wis` (alleen oude conceptversies), `vaste_map` (SPECIAL-USE, anders op naam).
  - `mail.rs` — ontleden met `mail-parser`, HTML opschonen met `ammonia` (scripts/formulieren weg, inline stijlen blijven);
    `cid:`-afbeeldingen worden data-URI's; bijlagen ophalen; Message-ID/References voor beantwoorden.
  - `versturen.rs` — concept → mail met `lettre` (alternative text+html, bijlagen van pc of uit een bestaand bericht),
    SMTP 465 = implicit TLS, anders STARTTLS. Vaste Message-ID per concept, zodat een oude versie in Concepten te vinden is.
  - `cache.rs` — **lokale kopie** van de kopregels (SQLite via `rusqlite` bundled, `kopie.sqlite` in de app-datamap, ~6 MB
    voor ~33.600 berichten). Tabellen `mappen` (pad, uidvalidity, klaar) en `koppen` (map, uid, afzender, onderwerp, datum,
    vlaggen, kolom `zoek` = kleine letters voor LIKE-zoeken, ~4 ms). Alleen een kopie: weggooien mag, wordt opnieuw opgebouwd.
    Bij afmelden gewist.
  - `sync.rs` — **achtergrondverbinding** (tweede IMAP-login): eerst de map met voorrang (waar de gebruiker naar kijkt), dan
    INBOX, dan alle mappen (eerste keer, daarna elk kwartier). Per map: `UID FETCH 1:* (FLAGS)` → verwijderd/gewijzigd/nieuw;
    nieuwe kopregels in stukken van 500 met `BODY.PEEK[HEADER.FIELDS (FROM SUBJECT DATE CONTENT-TYPE)]` + INTERNALDATE
    (terugval als Date ontbreekt). Daarna IDLE op INBOX (max 10 min). Events naar de interface: `map-gewijzigd`,
    `sync-voortgang`, `sync-fout`. Eerste volledige opbouw op ai-ubuntu: < 1 minuut.
  - `lib.rs` — per account een `AccountToestand` (verbinding, kopie `kopie-<adres>.sqlite`, sync-taak). Na versturen:
    APPEND in Verzonden, `\Answered` op het origineel, oude conceptversies weg. Archiveren → `Archives.<jaar van de mail>`.
    Verwijderen → prullenbak (nooit definitief). Bijlage openen = tijdelijk bestand + standaardprogramma.
    Tauri-opdrachten `huidig_account`, `inloggen`, `afmelden`, `mappen`, `berichten` (uit de kopie, `vanaf`/`aantal`),
    `zoek` (kopie, alle mappen), `zoek_in_tekst` (IMAP `UID SEARCH TEXT` op de server, één map), `bericht`. `mappen` doet STATUS per map (aantal/ongelezen) en maakt van dubbele vaste mappen (bv. `Sent` + `Sent Messages`)
    alleen de volste "Verzonden"; de andere blijft zichtbaar onder zijn eigen naam. Eén IMAP-verbinding, bij een fout één keer opnieuw verbinden (macro `met_verbinding!`).
- Interface (`src/`): `routes/+page.svelte` (accounts laden, laatst gebruikte account onthouden, lettertypen en thema),
  `lib/AccountFormulier.svelte` (toevoegen/wijzigen, servers automatisch), `lib/Opstellen.svelte` (opstelvenster: aanvullen
  van adressen uit de kopie, opmaak, ondertekening kiezen, bijlagen; sluiten = bewaren in Concepten), `lib/Hoofd.svelte`
  (alle drie de indelingen: A drie kolommen, B tabbladen + knoppen onderaan, C donker; klassen `.thema-a/b/c`),
  `lib/thema.ts` (keuze in `localStorage`, `data-thema` op `<html>`), `lib/Instellingen.svelte` (thema kiezen, afmelden),
  `lib/Pictogram.svelte` (lijnpictogrammen),
  `lib/Inloggen.svelte`, `lib/Inhoud.svelte` (mail-HTML in een shadow root; links openen in de browser),
  `lib/opmaak.ts` (datums, jaararchieven `Archives.<jaar>` herkennen), `lib/thema.css` (CSS-variabelen per thema). Lettertypen lokaal via @fontsource
  (Inter, Atkinson Hyperlegible, DM Sans): werkt zonder internet. In thema C staat de mailinhoud op een licht "vel papier".
- ⚠️ **Rust-bouwuitvoer staat buiten Syncthing**: `src-tauri/.cargo/config.toml` (niet in git) zet `target-dir` op
  `~/.cache/pro-art-mail-target`. Anders synct ~/Projects gigabytes. Op een nieuwe machine dat bestand meenemen of opnieuw maken.
- Bouwen/starten op ai-ubuntu (Rust via rustup in `~/.cargo`, systeempakketten `libwebkit2gtk-4.1-dev` e.a. geïnstalleerd 2026-10-22):
  ```bash
  export PATH=$HOME/.cargo/bin:$PATH
  npm install
  npx tauri dev                                # ontwikkelen
  npx tauri build --debug --no-bundle          # testversie → ~/.cache/pro-art-mail-target/debug/pro-art-mail
  npm run check                                # Svelte/TypeScript controleren
  ```

## Uitbrengen en updates (stap 5, opgezet 2026-10-22)
- **Nieuwe versie:** versie ophogen in `package.json` (tauri.conf.json leest die), committen, dan
  `git tag v0.x.y && git push origin main --tags`. GitHub Actions (`.github/workflows/uitbrengen.yml`, tauri-action) bouwt op
  `windows-latest` (NSIS `.exe`, per gebruiker, Nederlands) en `ubuntu-22.04` (AppImage + `.deb`; 22.04 = basis van Zorin 17)
  en zet alles met `latest.json` in een GitHub-release.
- **Automatische updates:** `tauri-plugin-updater`; de app kijkt bij het starten naar
  `https://github.com/roppunt/pro-art-mail/releases/latest/download/latest.json`, installeert en herstart (`src/lib/bijwerken.ts`).
  Windows: installMode `passive`. Linux: alleen de **AppImage** werkt zichzelf bij (niet de .deb).
- ⚠️ **Ondertekensleutel voor updates:** `~/.tauri/pro-art-mail.key` + `.key.wachtwoord` (600) op ai-ubuntu, en als GitHub-secrets
  `TAURI_SIGNING_PRIVATE_KEY(_PASSWORD)`. Publieke sleutel staat in `tauri.conf.json`. **Kwijt = bestaande installaties
  krijgen geen updates meer** → beide staan sinds 2026-11-19 ook in de sleutelkluis (`~/backup/maak-sleutelkluis.sh`, gpg, wachtwoord in Google onder kluis.rnlab.nl; zie ~/CLAUDE.md).
- Geen code-certificaat: Windows toont bij de eerste installatie "Windows heeft uw pc beschermd" → *Meer info* → *Toch uitvoeren*.
- Pictogram: `ontwerp/pictogram.svg` (envelop + drie verfstrepen), omgezet met `npx tauri icon ontwerp/pictogram.svg`.
- Lokaal een ondertekende release bouwen (test): sleutel in `TAURI_SIGNING_PRIVATE_KEY(_PASSWORD)` zetten, dan
  `npx tauri build --bundles appimage` (~2 min, AppImage ~88 MB).

## Versies
- **0.1.0** (2026-10-22): eerste versie, stap 1–5.
- **0.2.0** (2026-10-22): **sterren** (IMAP `\Flagged`, zelfde als vlag in eM Client/webmail/telefoon). Eerste wens uit de winkel:
  ze gebruiken de ster om elkaar te laten zien wat nog moet gebeuren. Ster per regel aan/uit, knop in het leesvenster, schijnmap
  **"Met ster"** (alle mappen; info@ had er al 306). Kopie kreeg kolom `gemarkeerd` (automatische migratie).
- **0.2.1** (2026-10-23): **Linux/AppImage vindbaar na sluiten** (melding Robert, Zorin-pc: na sluiten was het programma weg).
  `snelkoppeling.rs` regelt bij elke start (alleen als `$APPIMAGE` gezet is): AppImage gekopieerd naar
  `~/Applications/pro-art-mail.AppImage` (vaste plek, daar werkt de updater voortaan), menu-item
  `~/.local/share/applications/nl.pro-art.mail.desktop`, pictogram in `~/.local/share/icons/hicolor/256x256/apps/`, en
  één keer een icoon op het bureaublad (`gio … metadata::trusted true`; weggehaald = blijft weg, vlag in `~/.local/share/pro-art-mail/`).
  **Bevestigd door Robert op de Zorin-pc (2026-10-23): pictogram staat op het bureaublad.**
- **0.2.2** (2026-10-29): **afdrukken** (vraag uit de winkel). Printerknop in het leesvenster (`src/lib/afdrukken.ts`): zet een
  vel `#afdruk` direct in `<body>` met onderwerp, Van/Aan/Cc/Datum/bijlagenamen + inhoud (shadow root), `@media print` verbergt de rest
  van de app, wacht max. 3 s op afbeeldingen, dan `window.print()` (systeemdialoog: printer of PDF). Altijd zwart op wit, ook in thema C.
  Getest door Robert op ai-ubuntu (Linux) en bevestigd op Windows (2026-10-29).
- **0.2.3** (2026-10-31): **verzonden mail bij mailboxen zonder `Sent Messages`** (melding Robert, lijstenmakerij@). De standaard voor pro-art.nl is
  `Sent Messages`, maar lijstenmakerij@ heeft alleen `Sent`, dus de APPEND mislukte na het versturen (mail wel weg, geen kopie, concept wel gewist).
  `Verbinding::verzonden_map`: de ingestelde map als die bestaat, anders de vaste map van de mailbox.
  Bevestigd door Robert op de lijstenmakerij (2026-10-31).
- **0.2.4** (2026-11-04, uitgebracht 18:39): **app draait maar één keer** (`tauri-plugin-single-instance`, als eerste plugin; een tweede klik
  haalt het open venster naar voren). Aanleiding KANTOOR 2026-11-04: de app werd drie keer kort na elkaar gestart (13:47:59–13:48:06), elk exemplaar
  downloadde de 0.2.3-update en de derde installer liep vast op "Fout bij het schrijven naar bestand … pro-art-mail.exe" omdat de eerste de app al
  had herstart (op 23-10 ook al twee 0.2.0-downloads binnen 10 s). Daarnaast een **schermvullende melding tijdens het bijwerken** ("niet afsluiten en
  niet opnieuw op het icoon klikken"). Getest op ai-ubuntu: tweede start stopt meteen, één proces. Melding zelf niet visueel getest.
  Uitrol 2026-11-04 ~18:50 via SSH (akkoord Robert): kassa1 0.2.3→0.2.4, kassa2 0.2.2→0.2.4 (`setup.exe /S`), lijst-pc AppImage vervangen.
  KANTOOR stond uit tijdens de uitrol, maar is dezelfde avond bijgewerkt (volgens Robert; door ons niet gecontroleerd). Laptop lijstenmakerij: niemand kan erbij, werkt zichzelf bij bij de volgende start.
  Stil bijwerken op afstand: download + sha256, app netjes sluiten, `setup.exe /S`, en als hij draaide weer starten met een eenmalige `schtasks … /it /ru <gebruiker>`.
  ⚠️ Let op bij het nakijken: NSIS neemt de bouwtijd mee als bestandsdatum van `pro-art-mail.exe`; die datum zegt dus niets over wanneer de update is geïnstalleerd.

- **0.2.5** (2026-11-07, uitgebracht ~16:45, akkoord winkel): **prullenbak legen na 60 dagen** (vraag Robert; de prullenbak kon nergens geleegd worden en
  de server doet het niet zelf: info@ had 1.491 berichten in `Trash`, oudste februari 2024). De server weet niet wanneer iets in de prullenbak
  kwam (MOVE houdt INTERNALDATE), dus de kopie kreeg kolom `binnen` = wanneer déze pc het bericht voor het eerst zag (bij de migratie: nu,
  dus de eerste berichten verdwijnen ~2027-01-06). `sync.rs` `leeg_prullenbak` na elke ronde langs alle mappen: alleen de vaste prullenbak
  (niet `Deleted Messages`), alleen als de kopie compleet is en de UIDVALIDITY klopt, nooit berichten met een ster. Een pc die later
  begint telt zelf vanaf dan, dus nooit te vroeg. Definitief = ook weg in eM Client, webmail en telefoons. Strook in de prullenbak meldt het.

- **0.2.6** (2026-12-05, uitgebracht ~11:40, akkoord Robert): **volle mailbox** (melding Eline, lijstenmakerij@: sinds ~29-11 geen nieuwe mail, systeemlog lijst-pc
  vol met `[OVERQUOTA] Quota exceeded`; mailbox ~540 MB, limiet bij WBV vermoedelijk ~500 MB; Robert/Eline laten WBV de limiet verhogen).
  Verplaatsen naar de prullenbak is voor Dovecot een kopie en mislukt dan; `verwijder` geeft nu foutcode `MAILBOX_VOL`, de interface vraagt
  "Definitief verwijderen?" (`ask` van plugin-dialog) en roept `verwijder_definitief` aan (STORE \Deleted + UID EXPUNGE, lukt ook als hij vol is).
  In de prullenbak: knop "Definitief verwijderen" bij een bericht en "Prullenbak nu legen" in de strook (`leeg_prullenbak`, UID SEARCH ALL, ook mail met ster,
  na bevestiging). Niet getest tegen een echte volle mailbox of met echte mail (alleen gebouwd + `npm run check`).
  Nog open: bij een volle mailbox mislukt ook het bewaren van verzonden mail en concepten (APPEND).

- **0.2.7** (2026-12-11, akkoord Robert; selectie en Idee getest door Robert): **"Terug naar Postvak IN"** (vraag Robert: per ongeluk weggegooide mail terugzetten). Knop in het leesvenster
  in de prullenbak én de spammap (voor mail die ten onrechte als spam is gemarkeerd); gebruikt de bestaande `verplaats` naar de vaste inbox. Strook in de prullenbak
  wijst erop. Getest door Robert op ai-ubuntu (2026-12-11). Zet sinds de spamfilter-uitbreiding ook trefwoord `$NotJunk` (opdracht `naar_inbox`).
  **Spamfilter** (klacht Pro-Art over veel spam, akkoord Robert 2026-12-11; `spamfilter.rs`): nieuwe mail in INBOX van een **onbekende afzender**
  (nooit beantwoord/ster/teruggezet/in een andere map dan INBOX-spam-prullenbak, en nooit zelf naartoe gemaild) gaat naar Spam als
  (1) adres of domein eerder met de knop **Spam** gemarkeerd is (gratis maildiensten zoals gmail.com/ziggo.nl alleen per adres),
  (2) de domeinextensie niet in `GEWONE_EXTENSIES` staat (.homes, .shop, .lol…), of (3) geen eigen adres (pro-art.nl, lijstenmakerij-nijmegen.nl,
  domein van het account) in Aan/Cc staat. Handmatig gemarkeerd adres gaat altijd, ook als het bekend was. Vangnetten: alleen verplaatsen, alleen mail
  < 2 dagen oud (INTERNALDATE), alleen als de kopie van INBOX al compleet was, nooit `$NotJunk`. Reden als trefwoord op de server
  (`$Junk` + `ProArtSpam-<reden>`), zodat elke pc de uitleg in het leesvenster toont. Kopie kreeg kolommen `aan`, `niet_spam`, `spamreden`;
  eigen verzonden mail wordt eenmalig opnieuw opgehaald voor Aan/Cc (`binnen` blijft staan). Draait op elke pc met de app (meerdere pc's tegelijk = geen probleem).
  Nasimulatie regel 2 op 30 dagen (11-12): 0 van 238 in INBOX, 206 van 719 in de prullenbak, 68 van 121 in Junk. Regel 3 niet na te rekenen (Aan/Cc stond nog niet in de kopie).
  **Meerdere berichten selecteren** (wens Robert 2026-12-11): vinkje per regel, Ctrl-klik, Shift-klik (reeks). Balk boven de lijst met
  Gelezen/Ongelezen/Ster/Archiveren/Spam/Terug naar Postvak IN/Naar prullenbak of Definitief verwijderen (alleen wat bij de gekozen mappen past);
  per map één opdracht (bestaande Rust-opdrachten met UID-lijsten). Selectie verdwijnt bij een andere map of zoekopdracht. Alleen in `Hoofd.svelte`.
  **Knop "Idee"** (lamp, wens Robert 2026-12-11; `Suggestie.svelte`, opdracht `stuur_suggestie`, `idee.rs`): medewerker schrijft een idee (+ naam, per pc onthouden).
  De app doet één HTTPS-POST (eigen TLS via tokio-rustls, geen extra bibliotheek) naar `https://nieuwsbrief.rnlab.nl/pro-art-mail-idee`. Caddy laat alleen het
  **winkel-IP** door (anders 404), de dienst `pro-art-mail-idee` (rnlab, `127.0.0.1:3660`, code in `server/`, `server/deploy.sh`) eist de sleutel
  (`Authorization: Bearer`), max. 20 kB / 5.000 tekens / 30 per dag, en zet elk idee als JSON in `rnlab:/opt/pro-art-mail-idee/inbox/` (700).
  **Geen mailadres in de app** (besluit Robert: niet mailen, alleen de rondgang). Sleutel niet in de code: `option_env!("PRO_ART_MAIL_IDEE_SLEUTEL")` bij het bouwen
  (lokaal uit `~/.config/pro-art-mail/idee-sleutel`, 600; op GitHub als geheim); zonder sleutel geen knop. De rondgang (`~/rondgang/winkel/suggesties.py`, elk uur)
  haalt ze via `ssh rnlab` op → voorstel profiel winkel → bestand naar `verwerkt/`. In `db-backup.sh` (vps-data). Caddy-reservekopie `Caddyfile.bak.2026-12-11-idee`.

## Geschiedenis herschreven (2026-12-11, wens Robert)
Pro-Art kreeg meer spam en dacht dat het door de app kwam. Uit de tellingen bleek dat niet zo: de spamgolf begon al rond 1 oktober, weken vóór de app.
Toch stonden er sinds 22 oktober volledige winkeladressen in de openbare repo (34×, 3 adressen). Die zijn met `git filter-repo --replace-text`
uit de hele geschiedenis gehaald, en main plus alle tags zijn geforceerd gepusht. De bouwstraat stond daarbij tijdelijk uit, zodat er niets opnieuw gebouwd werd.
Releases, assets en `latest.json` zijn ongewijzigd gecontroleerd. Alle commit-hashes zijn veranderd.
Reservekopie van de oude geschiedenis: `~/backup/pro-art-mail-voor-herschrijven-20261211.git` (bevat de adressen, buiten Syncthing; mag weg zodra GitHub Support klaar is).
Een oude commit is op GitHub nog te openen via zijn hash. **Verzoek aan GitHub Support ingediend door Robert op 2026-12-11 13:29** (tekst: `lokaal/github-support-verzoek.txt`; antwoord komt naar zijn Gmail). Controle: `https://github.com/roppunt/pro-art-mail/commit/bc1fc65e37d794eee62c7c54c2a1d448ad1efd07` moet 404 geven.
Andere clones (laptop via Syncthing gaat vanzelf) niet meer pushen zonder eerst `git fetch && git reset --hard origin/main`.

## Open na 0.2.7 (2026-12-11)
- Wachten op GitHub Support (ingediend 2026-12-11); als de oude commit 404 geeft: reservekopie oude geschiedenis verwijderen (opruimlijst O024).
- In de winkel controleren of het lampje (knop "Idee") zichtbaar is na de update: bewijst dat de sleutel in de officiële GitHub-build zit.
- De eerste dagen de spammap nalopen op valse positieven (spamfilter).
- V158 in de rondgang is een testidee: Robert mag het afwijzen.
- Nog open uit 0.2.6: APPEND (verzonden/concepten bewaren) bij een volle mailbox.

## Volgende stappen (stand 2026-10-22)
- ✅ **Automatische updates werken** op Windows én Zorin (bevestigd door Robert 2026-10-23).
- ~~Ondertekensleutel in wachtwoordbeheerder~~ gedaan 2026-11-19: in de sleutelkluis (gemaild, op de telefoon van Robert).
- ✅ **Uitgerold op alle vijf de winkel-pc's** (bevestigd door Robert 2026-10-23): kantoor-pc, 2 kassa's en laptop lijstenmakerij (.exe), Zorin-pc (AppImage 0.2.1).
- Vóór eM Client weg kan: nagaan of eM Client **lokale mappen of contacten** heeft die niet op de server staan.
- Ondertekeningen: Robert overlegt nog in de winkel.
- Adres **lijstenmakerij@** (pro-art.nl) bestaat ook (gezien op telefoon): in de app toevoegen waar nodig.

## Ideeën voor later
- "Verzonden" als samengevoegde weergave van `Sent` + `Sent Messages` (zolang webmail en eM Client naast de app gebruikt worden).

## Stappenplan
1. ✅ Basis: verbinden, mappen, postvak IN, bericht lezen (alleen lezen). Getest door Robert op ai-ubuntu 2026-10-22: inloggen werkt, mails zichtbaar.
2. ✅ (2026-10-22, goedgekeurd door Robert, gepusht) De drie thema's (A/B/C) + keuze in Instellingen, per pc onthouden.
3. ✅ (2026-10-22, goedgekeurd, gepusht; tekstzoeken op de server < 1 s) Zoeken en snel bladeren (lokale SQLite-kopie), vloeiend scrollen, IDLE.
4. ✅ (2026-10-22, getest door Robert: versturen, beantwoorden, bijlagen, archiveren, verwijderen, concepten, ondertekening; gepusht) Beantwoorden/allen/doorsturen/nieuw, concepten, ondertekeningen,
   bijlagen openen/opslaan/toevoegen, gelezen/ongelezen, archiveren, verwijderen, **meerdere accounts**.
5. ✅ (opgezet 2026-10-22) Windows-installatie + automatische updates via GitHub (`roppunt/pro-art-mail`, **openbaar**).
   **v0.1.0 uitgebracht 2026-10-22** (bouw ~10 min; .exe 4 MB, AppImage 81 MB, .deb 6 MB). **Draait sinds 2026-10-22 op de kantoor-pc (Acer XC-840): werkt goed en snel (Robert).**
