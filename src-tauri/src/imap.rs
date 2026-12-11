//! Verbinding met de IMAP-server. Berichten worden altijd met BODY.PEEK opgehaald, dus openen
//! alleen verandert niets; gelezen markeren gebeurt bewust met `markeer`. De achtergrondverbinding
//! (sync.rs) opent mappen alleen-lezen (EXAMINE), de verbinding voor de gebruiker met SELECT.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result, anyhow};
use async_imap::types::{Flag, NameAttribute};
use async_imap::Session;
use futures::TryStreamExt;
use serde::Serialize;
use tokio::net::TcpStream;
use tokio::sync::Notify;
use tokio_rustls::client::TlsStream;
use tokio_rustls::rustls::pki_types::ServerName;
use tokio_rustls::rustls::{ClientConfig, RootCertStore};
use tokio_rustls::TlsConnector;

use crate::{cache, mail};

pub type ImapSessie = Session<TlsStream<TcpStream>>;

/// Trefwoord (IMAP keyword) voor "dit is geen spam", zoals Thunderbird en Apple Mail het ook gebruiken.
pub const NIET_SPAM: &str = "$NotJunk";
/// Trefwoord voor spam, met daarnaast `ProArtSpam-<reden>` zodat elke pc ziet waarom.
pub const SPAM: &str = "$Junk";
pub const SPAM_VOORVOEGSEL: &str = "ProArtSpam-";

pub struct Verbinding {
    sessie: ImapSessie,
    /// Welke map nu open staat, om niet bij elke opdracht opnieuw te openen.
    open_map: Option<String>,
    alleen_lezen: bool,
    /// Server kent UID MOVE (RFC 6851); anders kopiëren + verwijderen.
    heeft_move: bool,
}

#[derive(Serialize, Clone)]
pub struct Map {
    /// Naam zoals de server hem kent (nodig om hem te openen).
    pub pad: String,
    /// Leesbare naam, zonder `INBOX.`-voorvoegsel.
    pub naam: String,
    /// inbox | concepten | verzonden | spam | prullenbak | archief | gewoon
    pub soort: String,
    pub scheiding: String,
    pub aantal: u32,
    pub ongelezen: u32,
}


pub async fn verbind(host: &str, poort: u16, gebruiker: &str, wachtwoord: &str, alleen_lezen: bool) -> Result<Verbinding> {
    let mut wortels = RootCertStore::empty();
    wortels.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    let config = ClientConfig::builder().with_root_certificates(wortels).with_no_client_auth();
    let tcp = tokio::time::timeout(std::time::Duration::from_secs(15), TcpStream::connect((host, poort)))
        .await
        .context("De mailserver reageert niet")?
        .context("Kan de mailserver niet bereiken")?;
    let naam = ServerName::try_from(host.to_string())?;
    let tls = TlsConnector::from(Arc::new(config))
        .connect(naam, tcp)
        .await
        .context("Beveiligde verbinding mislukt")?;
    let mut client = async_imap::Client::new(tls);
    client.read_response().await?.ok_or_else(|| anyhow!("Geen welkomstbericht van de server"))?;
    let sessie = client.login(gebruiker, wachtwoord).await.map_err(|(e, _)| match e {
        async_imap::error::Error::No(_) | async_imap::error::Error::Bad(_) => {
            anyhow!("Inloggen geweigerd: klopt het wachtwoord?")
        }
        e => anyhow!(e).context("Inloggen mislukt"),
    })?;
    let mut sessie = sessie;
    let heeft_move = sessie.capabilities().await.map(|c| c.has_str("MOVE")).unwrap_or(false);
    Ok(Verbinding { sessie, open_map: None, alleen_lezen, heeft_move })
}

impl Verbinding {
    pub async fn mappen(&mut self) -> Result<Vec<Map>> {
        let namen: Vec<_> = self.sessie.list(Some(""), Some("*")).await?.try_collect().await?;
        let mut uit = Vec::new();
        for n in &namen {
            if n.attributes().iter().any(|a| matches!(a, NameAttribute::NoSelect)) {
                continue;
            }
            let pad = n.name().to_string();
            let scheiding = n.delimiter().unwrap_or(".").to_string();
            let leesbaar = utf7_imap::decode_utf7_imap(pad.clone());
            let kort = leesbaar
                .strip_prefix(&format!("INBOX{scheiding}"))
                .unwrap_or(&leesbaar)
                .to_string();
            let soort = soort_van(&pad, &kort, n.attributes());
            let naam = match soort {
                "inbox" => "Postvak IN".into(),
                "concepten" => "Concepten".into(),
                "verzonden" => "Verzonden".into(),
                "spam" => "Spam".into(),
                "prullenbak" => "Prullenbak".into(),
                "archief" => "Archief".into(),
                _ => kort,
            };
            let st = self.sessie.status(&pad, "(MESSAGES UNSEEN)").await?;
            uit.push(Map { pad, naam, soort: soort.into(), scheiding, aantal: st.exists, ongelezen: st.unseen.unwrap_or(0) });
        }
        // Dubbele vaste mappen (bv. `Sent` én `Sent Messages`, door verschillende mailprogramma's
        // aangemaakt): de volste blijft "Verzonden", de rest wordt een gewone map met zijn eigen naam.
        let mut volgorde: Vec<usize> = (0..uit.len()).collect();
        volgorde.sort_by_key(|&i| std::cmp::Reverse(uit[i].aantal));
        let mut gezien = std::collections::HashSet::new();
        for i in volgorde {
            let m = &mut uit[i];
            if m.soort != "gewoon" && m.soort != "inbox" && !gezien.insert(m.soort.clone()) {
                m.soort = "gewoon".into();
                let leesbaar = utf7_imap::decode_utf7_imap(m.pad.clone());
                m.naam = leesbaar.strip_prefix(&format!("INBOX{}", m.scheiding)).unwrap_or(&leesbaar).to_string();
            }
        }
        Ok(uit)
    }

    /// Opent een map (EXAMINE of SELECT, zie `alleen_lezen`). Geeft (UIDVALIDITY, aantal berichten).
    pub async fn open(&mut self, map: &str) -> Result<(u32, u32)> {
        let mb = if self.alleen_lezen { self.sessie.examine(map).await } else { self.sessie.select(map).await }
            .with_context(|| format!("Kan map {map} niet openen"))?;
        self.open_map = Some(map.to_string());
        Ok((mb.uid_validity.unwrap_or(0), mb.exists))
    }

    async fn zorg_open(&mut self, map: &str) -> Result<()> {
        if self.open_map.as_deref() != Some(map) {
            self.open(map).await?;
        }
        Ok(())
    }

    /// Pad van een vaste map ("verzonden", "concepten", "prullenbak", "archief") zonder STATUS:
    /// eerst op server-kenmerk (SPECIAL-USE), anders op naam.
    pub async fn vaste_map(&mut self, soort: &str) -> Result<Option<(String, String)>> {
        let namen: Vec<_> = self.sessie.list(Some(""), Some("*")).await?.try_collect().await?;
        let mut op_naam = None;
        for n in &namen {
            let pad = n.name().to_string();
            let scheiding = n.delimiter().unwrap_or(".").to_string();
            let met_kenmerk = n.attributes().iter().any(|a| {
                matches!((soort, a), ("verzonden", NameAttribute::Sent) | ("concepten", NameAttribute::Drafts)
                    | ("prullenbak", NameAttribute::Trash) | ("archief", NameAttribute::Archive) | ("spam", NameAttribute::Junk))
            });
            if met_kenmerk {
                return Ok(Some((pad, scheiding)));
            }
            let leesbaar = utf7_imap::decode_utf7_imap(pad.clone());
            let kort = leesbaar.strip_prefix(&format!("INBOX{scheiding}")).unwrap_or(&leesbaar).to_string();
            if op_naam.is_none() && soort_van(&pad, &kort, &[]) == soort {
                op_naam = Some((pad, scheiding));
            }
        }
        Ok(op_naam)
    }

    /// Map voor verstuurde mail: de ingestelde als die in deze mailbox bestaat, anders de vaste map.
    /// Niet elke pro-art.nl-mailbox heeft `Sent Messages` (lijstenmakerij@ heeft alleen `Sent`).
    pub async fn verzonden_map(&mut self, ingesteld: &str) -> Result<Option<String>> {
        if !ingesteld.is_empty() && self.mappaden().await?.iter().any(|p| p == ingesteld) {
            return Ok(Some(ingesteld.to_string()));
        }
        Ok(self.vaste_map("verzonden").await?.map(|m| m.0))
    }

    /// Alle selecteerbare mappen, zonder verdere gegevens (voor het bijwerken van de kopie).
    pub async fn mappaden(&mut self) -> Result<Vec<String>> {
        let namen: Vec<_> = self.sessie.list(Some(""), Some("*")).await?.try_collect().await?;
        Ok(namen
            .iter()
            .filter(|n| !n.attributes().iter().any(|a| matches!(a, NameAttribute::NoSelect)))
            .map(|n| n.name().to_string())
            .collect())
    }

    /// UID en vlaggen van alle berichten in de open map. Ook de manier om te zien welke berichten
    /// er niet meer zijn (ongeveer 35 bytes per bericht, dus ~1 MB voor 27.000 berichten).
    pub async fn alle_vlaggen(&mut self) -> Result<HashMap<u32, cache::Vlaggen>> {
        let fetches: Vec<_> = self.sessie.uid_fetch("1:*", "(UID FLAGS)").await?.try_collect().await?;
        Ok(fetches
            .iter()
            .filter_map(|f| {
                let gelezen = f.flags().any(|v| matches!(v, Flag::Seen));
                let beantwoord = f.flags().any(|v| matches!(v, Flag::Answered));
                let ster = f.flags().any(|v| matches!(v, Flag::Flagged));
                Some((f.uid?, (gelezen, beantwoord, ster)))
            })
            .collect())
    }

    /// Kopregels van de gegeven UID's (alleen de velden die de lijst nodig heeft).
    pub async fn koppen(&mut self, map: &str, uids: &[u32]) -> Result<Vec<mail::Kop>> {
        self.zorg_open(map).await?;
        let fetches: Vec<_> = self
            .sessie
            .uid_fetch(
                uid_reeks(uids),
                "(UID FLAGS RFC822.SIZE INTERNALDATE BODY.PEEK[HEADER.FIELDS (FROM TO CC SUBJECT DATE CONTENT-TYPE)])",
            )
            .await?
            .try_collect()
            .await?;
        Ok(fetches
            .iter()
            .filter_map(|f| {
                let gelezen = f.flags().any(|v| matches!(v, Flag::Seen));
                let beantwoord = f.flags().any(|v| matches!(v, Flag::Answered));
                let mut k = mail::kop(map, f.uid?, gelezen, beantwoord, f.size.unwrap_or(0), f.header()?);
                k.gemarkeerd = f.flags().any(|v| matches!(v, Flag::Flagged));
                for vlag in f.flags() {
                    if let Flag::Custom(t) = vlag {
                        if t.eq_ignore_ascii_case(NIET_SPAM) {
                            k.niet_spam = true;
                        } else if let Some(r) = t.strip_prefix(SPAM_VOORVOEGSEL) {
                            k.spamreden = r.to_lowercase();
                        }
                    }
                }
                k.ontvangen = f.internal_date().map(|d| d.timestamp()).unwrap_or(0);
                if k.datum <= 0 {
                    // Geen (geldige) Date-kopregel: dan de ontvangstdatum van de server.
                    k.datum = f.internal_date().map(|d| d.timestamp()).unwrap_or(0);
                }
                Some(k)
            })
            .collect())
    }

    /// Laat de server zoeken in de volledige tekst van de berichten in één map.
    pub async fn zoek_tekst(&mut self, map: &str, tekst: &str) -> Result<Vec<u32>> {
        self.zorg_open(map).await?;
        let mut voorwaarden = Vec::new();
        for woord in tekst.split_whitespace() {
            let schoon: String = woord.chars().filter(|c| !c.is_control() && *c != '"' && *c != '\\').collect();
            if !schoon.is_empty() {
                voorwaarden.push(format!("TEXT \"{schoon}\""));
            }
        }
        if voorwaarden.is_empty() {
            return Ok(vec![]);
        }
        let uids = self.sessie.uid_search(format!("CHARSET UTF-8 {}", voorwaarden.join(" "))).await?;
        Ok(uids.into_iter().collect())
    }

    /// Wacht (IDLE) op nieuws in de open map, tot `max` verstreken is of `signaal` komt.
    /// Geeft de verbinding daarna terug; IDLE neemt hem tijdelijk over.
    pub async fn wacht(self, signaal: &Notify, max: Duration) -> Result<Self> {
        let (open_map, alleen_lezen, heeft_move) = (self.open_map, self.alleen_lezen, self.heeft_move);
        let mut handle = self.sessie.idle();
        handle.init().await?;
        {
            let (klaar, stop) = handle.wait_with_timeout(max);
            tokio::pin!(klaar);
            let mut stop = Some(stop);
            tokio::select! {
                r = &mut klaar => { r?; }
                _ = signaal.notified() => {
                    drop(stop.take());
                    klaar.await?;
                }
            }
        }
        let sessie = handle.done().await?;
        Ok(Verbinding { sessie, open_map, alleen_lezen, heeft_move })
    }

    /// Het volledige bericht zoals het op de server staat (zonder het als gelezen te markeren).
    pub async fn ruw(&mut self, map: &str, uid: u32) -> Result<Vec<u8>> {
        self.zorg_open(map).await?;
        let fetches: Vec<_> = self.sessie.uid_fetch(uid.to_string(), "(UID BODY.PEEK[])").await?.try_collect().await?;
        let f = fetches.first().ok_or_else(|| anyhow!("Bericht niet gevonden (misschien verplaatst)"))?;
        Ok(f.body().ok_or_else(|| anyhow!("Leeg bericht"))?.to_vec())
    }

    pub async fn bericht(&mut self, map: &str, uid: u32) -> Result<mail::Bericht> {
        let ruw = self.ruw(map, uid).await?;
        mail::bericht(uid, &ruw)
    }

    /// Gelezen of ongelezen markeren.
    pub async fn markeer(&mut self, map: &str, uids: &[u32], gelezen: bool) -> Result<()> {
        self.zorg_open(map).await?;
        let teken = if gelezen { "+" } else { "-" };
        let _: Vec<_> = self.sessie.uid_store(uid_reeks(uids), format!("{teken}FLAGS.SILENT (\\Seen)")).await?.try_collect().await?;
        Ok(())
    }

    /// Ster aan of uit (IMAP \Flagged; dezelfde markering als de vlag in eM Client en de webmail).
    pub async fn ster(&mut self, map: &str, uids: &[u32], aan: bool) -> Result<()> {
        self.zorg_open(map).await?;
        let teken = if aan { "+" } else { "-" };
        let _: Vec<_> = self.sessie.uid_store(uid_reeks(uids), format!("{teken}FLAGS.SILENT (\\Flagged)")).await?.try_collect().await?;
        Ok(())
    }

    /// Beantwoord-vlag zetten (na versturen van een antwoord).
    pub async fn markeer_beantwoord(&mut self, map: &str, uid: u32) -> Result<()> {
        self.zorg_open(map).await?;
        let _: Vec<_> = self.sessie.uid_store(uid.to_string(), "+FLAGS.SILENT (\\Answered)").await?.try_collect().await?;
        Ok(())
    }

    /// Verplaatst berichten naar een andere map (UID MOVE, of kopiëren + verwijderen).
    pub async fn verplaats(&mut self, map: &str, uids: &[u32], doel: &str) -> Result<()> {
        self.zorg_open(map).await?;
        let reeks = uid_reeks(uids);
        if self.heeft_move {
            self.sessie.uid_mv(&reeks, doel).await?;
        } else {
            self.sessie.uid_copy(&reeks, doel).await?;
            let _: Vec<_> = self.sessie.uid_store(&reeks, "+FLAGS.SILENT (\\Deleted)").await?.try_collect().await?;
            let _: Vec<_> = self.sessie.uid_expunge(&reeks).await?.try_collect().await?;
        }
        Ok(())
    }

    /// Zet of haalt trefwoorden (bv. `$NotJunk`). Mislukt dat (server zonder trefwoorden),
    /// dan gaat het gewoon door: trefwoorden zijn alleen een hulpmiddel voor het spamfilter.
    pub async fn trefwoorden(&mut self, map: &str, uids: &[u32], erbij: &[&str], eraf: &[&str]) -> Result<()> {
        self.zorg_open(map).await?;
        let reeks = uid_reeks(uids);
        for (teken, lijst) in [("-", eraf), ("+", erbij)] {
            if lijst.is_empty() {
                continue;
            }
            let opdracht = format!("{teken}FLAGS.SILENT ({})", lijst.join(" "));
            match self.sessie.uid_store(&reeks, opdracht).await {
                Ok(s) => {
                    if let Err(e) = s.try_collect::<Vec<_>>().await {
                        eprintln!("trefwoorden {lijst:?} in {map}: {e}");
                    }
                }
                Err(e) => eprintln!("trefwoorden {lijst:?} in {map}: {e}"),
            }
        }
        Ok(())
    }

    /// Spamfilter op de achtergrondverbinding: zet `$Junk` + `ProArtSpam-<reden>` en verplaatst
    /// naar de spammap (opent de map daarvoor even met SELECT). Doet niets als de map intussen een
    /// andere UIDVALIDITY heeft. Een UID die er niet meer is (een andere pc was eerder) is geen fout.
    pub async fn naar_spam(&mut self, map: &str, uidvalidity: u32, uids: &[u32], reden: &str, spammap: &str) -> Result<bool> {
        if uids.is_empty() {
            return Ok(false);
        }
        let mb = self.sessie.select(map).await.with_context(|| format!("Kan map {map} niet openen"))?;
        // Staat nu met SELECT open, dus `trefwoorden` en `verplaats` openen hem niet opnieuw.
        self.open_map = Some(map.to_string());
        let uitkomst = async {
            if mb.uid_validity != Some(uidvalidity) {
                return Ok(false);
            }
            let reden_tw = format!("{SPAM_VOORVOEGSEL}{reden}");
            self.trefwoorden(map, uids, &[SPAM, &reden_tw], &[NIET_SPAM]).await?;
            self.verplaats(map, uids, spammap).await?;
            Ok(true)
        }
        .await;
        // Volgende `open` opent de map weer zoals deze verbinding hoort (EXAMINE of SELECT).
        self.open_map = None;
        uitkomst
    }

    /// Maakt een map aan als hij nog niet bestaat (bv. `Archives.2026`).
    pub async fn zorg_map(&mut self, map: &str) -> Result<()> {
        if !self.mappaden().await?.iter().any(|m| m == map) {
            self.sessie.create(map).await.with_context(|| format!("Kan map {map} niet aanmaken"))?;
            let _ = self.sessie.subscribe(map).await;
        }
        Ok(())
    }

    /// Zet een volledig bericht in een map (verzonden mail, concepten).
    pub async fn bewaar_in(&mut self, map: &str, vlaggen: &str, ruw: &[u8]) -> Result<()> {
        self.sessie.append(map, Some(vlaggen), None, ruw).await.with_context(|| format!("Kan niet bewaren in {map}"))?;
        Ok(())
    }

    /// Verwijdert berichten definitief (oude conceptversies, de prullenbak, of op verzoek als de mailbox vol is).
    pub async fn wis(&mut self, map: &str, uids: &[u32]) -> Result<()> {
        if uids.is_empty() {
            return Ok(());
        }
        self.zorg_open(map).await?;
        let reeks = uid_reeks(uids);
        let _: Vec<_> = self.sessie.uid_store(&reeks, "+FLAGS.SILENT (\\Deleted)").await?.try_collect().await?;
        let _: Vec<_> = self.sessie.uid_expunge(&reeks).await?.try_collect().await?;
        Ok(())
    }

    /// Verwijdert berichten definitief, ook op de achtergrondverbinding (opent de map dan even met
    /// SELECT). Doet niets als de map intussen een andere UIDVALIDITY heeft: dan horen de UID's
    /// bij andere berichten. Geeft terug of er gewist is.
    pub async fn wis_definitief(&mut self, map: &str, uidvalidity: u32, uids: &[u32]) -> Result<bool> {
        if uids.is_empty() {
            return Ok(false);
        }
        let mb = self.sessie.select(map).await.with_context(|| format!("Kan map {map} niet openen"))?;
        // Volgende `open` opent de map weer zoals deze verbinding hoort (EXAMINE of SELECT).
        self.open_map = None;
        if mb.uid_validity != Some(uidvalidity) {
            return Ok(false);
        }
        for stuk in uids.chunks(500) {
            let reeks = uid_reeks(stuk);
            let _: Vec<_> = self.sessie.uid_store(&reeks, "+FLAGS.SILENT (\\Deleted)").await?.try_collect().await?;
            let _: Vec<_> = self.sessie.uid_expunge(&reeks).await?.try_collect().await?;
        }
        Ok(true)
    }

    /// UID's van alle berichten in een map (om de prullenbak te legen).
    pub async fn alle_uids(&mut self, map: &str) -> Result<Vec<u32>> {
        self.zorg_open(map).await?;
        Ok(self.sessie.uid_search("ALL").await?.into_iter().collect())
    }

    /// UID's van berichten met een bepaalde Message-ID (om een oud concept terug te vinden).
    pub async fn zoek_message_id(&mut self, map: &str, message_id: &str) -> Result<Vec<u32>> {
        self.zorg_open(map).await?;
        let schoon: String = message_id.chars().filter(|c| !c.is_control() && *c != '"' && *c != '\\').collect();
        Ok(self.sessie.uid_search(format!("HEADER Message-ID \"{schoon}\"")).await?.into_iter().collect())
    }

    pub async fn afmelden(mut self) {
        let _ = self.sessie.logout().await;
    }
}

fn soort_van(pad: &str, kort: &str, attr: &[NameAttribute<'_>]) -> &'static str {
    if pad.eq_ignore_ascii_case("INBOX") {
        return "inbox";
    }
    for a in attr {
        match a {
            NameAttribute::Drafts => return "concepten",
            NameAttribute::Sent => return "verzonden",
            NameAttribute::Junk => return "spam",
            NameAttribute::Trash => return "prullenbak",
            NameAttribute::Archive => return "archief",
            _ => {}
        }
    }
    // Dovecot zonder SPECIAL-USE: op naam herkennen.
    match kort.to_lowercase().as_str() {
        "drafts" | "concepten" => "concepten",
        "sent" | "sent items" | "sent messages" | "verzonden" | "verzonden items" => "verzonden",
        "junk" | "spam" | "ongewenste e-mail" => "spam",
        "trash" | "deleted items" | "deleted messages" | "prullenbak" | "verwijderde items" => "prullenbak",
        _ => "gewoon",
    }
}

/// Maakt van UID's een compacte reeks voor IMAP: [1,2,3,7,9,10] → "1:3,7,9:10".
fn uid_reeks(uids: &[u32]) -> String {
    let mut v = uids.to_vec();
    v.sort_unstable();
    let mut delen = Vec::new();
    let mut i = 0;
    while i < v.len() {
        let begin = v[i];
        while i + 1 < v.len() && v[i + 1] == v[i] + 1 {
            i += 1;
        }
        delen.push(if begin == v[i] { begin.to_string() } else { format!("{begin}:{}", v[i]) });
        i += 1;
    }
    delen.join(",")
}

#[cfg(test)]
mod tests {
    #[test]
    fn uid_reeks() {
        assert_eq!(super::uid_reeks(&[9, 1, 2, 3, 7, 10]), "1:3,7,9:10");
        assert_eq!(super::uid_reeks(&[5]), "5");
    }
}
