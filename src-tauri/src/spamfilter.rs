//! Spamfilter voor nieuwe mail in het postvak IN (v0.2.7, besluit Robert 2026-12-11).
//!
//! Drie regels, alleen voor afzenders die de winkel niet kent (zie `Cache::is_bekend`):
//! 1. `handmatig`/`domein`: het adres, of iemand van hetzelfde domein, is eerder met de Spam-knop
//!    gemarkeerd. Bij gratis maildiensten (gmail.com, hotmail.com, ziggo.nl, …) alleen het adres zelf.
//! 2. `extensie`: het domein van de afzender eindigt niet op een gangbare extensie (.homes, .shop, …).
//! 3. `nietaanons`: geen enkel eigen adres staat in Aan of Cc (spam die via Bcc binnenkomt).
//!
//! Vangnetten: er wordt nooit iets verwijderd, alleen naar Spam verplaatst; alleen mail die minder
//! dan `MAX_LEEFTIJD` geleden binnenkwam en alleen als de kopie van het postvak IN al compleet was
//! (een nieuwe pc filtert dus geen oude mail); berichten met `$NotJunk` (teruggezet) blijven staan.
//! De reden gaat als trefwoord mee naar de server, zodat elke pc hem kan tonen.

use anyhow::Result;

use crate::cache::Cache;
use crate::mail::Kop;

/// Alleen mail die korter dan zoveel seconden geleden binnenkwam (2 dagen).
const MAX_LEEFTIJD: i64 = 2 * 86400;

/// Domeinen van de winkel zelf (naast het domein van het account). Mail naar of van deze domeinen
/// is "aan ons gericht"; doorgestuurde mail van lijstenmakerij-nijmegen.nl hoort daar ook bij.
const EIGEN_DOMEINEN: &[&str] = &["pro-art.nl", "lijstenmakerij-nijmegen.nl"];

/// Gangbare extensies; afzenders met een andere extensie zijn verdacht als de winkel ze niet kent.
const GEWONE_EXTENSIES: &[&str] = &["nl", "com", "eu", "be", "de", "fr", "net", "org", "nu", "uk", "it", "es", "at", "ch"];

/// Gratis maildiensten: daar blokkeert de Spam-knop alleen het adres, nooit het hele domein.
const GRATIS_DOMEINEN: &[&str] = &[
    "gmail.com", "googlemail.com", "hotmail.com", "hotmail.nl", "outlook.com", "outlook.nl", "live.com", "live.nl", "msn.com",
    "yahoo.com", "yahoo.nl", "icloud.com", "me.com", "mac.com", "aol.com", "gmx.com", "gmx.net", "gmx.de", "web.de",
    "proton.me", "protonmail.com", "ziggo.nl", "kpnmail.nl", "kpnplanet.nl", "planet.nl", "hetnet.nl", "home.nl", "xs4all.nl",
    "telfort.nl", "tele2.nl", "online.nl", "casema.nl", "chello.nl", "upcmail.nl", "quicknet.nl", "zeelandnet.nl", "caiway.nl",
    "solcon.nl", "freeler.nl", "wxs.nl", "versatel.nl", "telenet.be", "skynet.be",
];

pub fn eigen_domeinen(account: &str) -> Vec<String> {
    let mut d: Vec<String> = EIGEN_DOMEINEN.iter().map(|s| s.to_string()).collect();
    if let Some(eigen) = domein(account) {
        if !d.contains(&eigen) {
            d.push(eigen);
        }
    }
    d
}

fn domein(adres: &str) -> Option<String> {
    let d = adres.rsplit_once('@')?.1.trim().trim_end_matches('.').to_lowercase();
    (!d.is_empty()).then_some(d)
}

fn is_eigen(adres: &str, domeinen: &[String]) -> bool {
    domein(adres).is_some_and(|d| domeinen.contains(&d))
}

/// Mappen waarin een bericht níet betekent dat de afzender bekend is: postvak IN, spam en prullenbakken.
pub fn uitgezonderde_mappen(paden: &[String]) -> Vec<String> {
    paden
        .iter()
        .filter(|p| {
            let laatste = p.rsplit(['.', '/']).next().unwrap_or(p).to_lowercase();
            p.eq_ignore_ascii_case("INBOX")
                || matches!(
                    laatste.as_str(),
                    "junk" | "spam" | "ongewenste e-mail" | "trash" | "deleted items" | "deleted messages" | "prullenbak" | "verwijderde items"
                )
        })
        .cloned()
        .collect()
}

/// Regel 2 en 3 los van de kopie, zodat ze te testen zijn. Geeft de reden, of `None`.
fn verdacht(k: &Kop, domeinen: &[String]) -> Option<&'static str> {
    let d = domein(&k.van_adres)?;
    let extensie = d.rsplit('.').next().unwrap_or_default();
    if !GEWONE_EXTENSIES.contains(&extensie) {
        return Some("extensie");
    }
    if let Some(aan) = &k.aan {
        if !aan.iter().any(|a| is_eigen(a, domeinen)) {
            return Some("nietaanons");
        }
    }
    None
}

/// Beslist per nieuw bericht in het postvak IN of het naar Spam moet. Geeft (uid, reden).
pub fn beoordeel(cache: &Cache, account: &str, nieuw: &[Kop], spammap: &str, uitgezonderd: &[String]) -> Result<Vec<(u32, &'static str)>> {
    let domeinen = eigen_domeinen(account);
    let nu = chrono_nu();
    let mut uit = Vec::new();
    for k in nieuw {
        let adres = k.van_adres.trim().to_lowercase();
        if k.niet_spam || adres.is_empty() || k.ontvangen <= 0 || nu - k.ontvangen > MAX_LEEFTIJD || is_eigen(&adres, &domeinen) {
            continue;
        }
        // Met de Spam-knop gemarkeerd adres: altijd, ook als het eerder bekend was.
        if cache.handmatig_spam(spammap, &adres, None)? {
            uit.push((k.uid, "handmatig"));
            continue;
        }
        if cache.is_bekend(&adres, uitgezonderd, &domeinen)? {
            continue;
        }
        if let Some(d) = domein(&adres).filter(|d| !GRATIS_DOMEINEN.contains(&d.as_str())) {
            if cache.handmatig_spam(spammap, &adres, Some(&d))? {
                uit.push((k.uid, "domein"));
                continue;
            }
        }
        if let Some(reden) = verdacht(k, &domeinen) {
            uit.push((k.uid, reden));
        }
    }
    Ok(uit)
}

fn chrono_nu() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kop(van: &str, aan: Option<&[&str]>) -> Kop {
        Kop {
            map: "INBOX".into(),
            uid: 1,
            van_naam: String::new(),
            van_adres: van.into(),
            onderwerp: String::new(),
            datum: 0,
            gelezen: false,
            beantwoord: false,
            grootte: 0,
            bijlage: false,
            gemarkeerd: false,
            spamreden: String::new(),
            aan: aan.map(|a| a.iter().map(|s| s.to_string()).collect()),
            ontvangen: chrono_nu(),
            niet_spam: false,
        }
    }

    /// Eigen adres opgebouwd uit `EIGEN_DOMEINEN`, zodat er geen volledig winkeladres in de
    /// (openbare) broncode staat: adresverzamelaars van spammers lezen GitHub uit.
    fn eigen_adres(i: usize) -> String {
        format!("info@{}", EIGEN_DOMEINEN[i])
    }

    #[test]
    fn regels() {
        let w_s = eigen_adres(0);
        let w = w_s.as_str();
        let l_s = eigen_adres(1);
        let l = l_s.as_str();
        let d = eigen_domeinen(w);
        assert_eq!(verdacht(&kop("x@cukkar.homes", Some(&[w])), &d), Some("extensie"));
        assert_eq!(verdacht(&kop("x@bedrijf.nl", Some(&["iemand@voorbeeld.nl"])), &d), Some("nietaanons"));
        assert_eq!(verdacht(&kop("x@bedrijf.nl", Some(&[])), &d), Some("nietaanons"));
        assert_eq!(verdacht(&kop("x@bedrijf.nl", Some(&[w])), &d), None);
        // Doorgestuurd van het andere eigen domein telt als "aan ons".
        assert_eq!(verdacht(&kop("x@bedrijf.nl", Some(&[l])), &d), None);
        // Aan/Cc onbekend: regel 3 niet toepassen.
        assert_eq!(verdacht(&kop("x@bedrijf.nl", None), &d), None);
    }

    #[test]
    fn mappen() {
        let p: Vec<String> = ["INBOX", "Junk", "INBOX.spam", "Trash", "Deleted Messages", "Archives.2021", "Sent"].iter().map(|s| s.to_string()).collect();
        assert_eq!(uitgezonderde_mappen(&p), ["INBOX", "Junk", "INBOX.spam", "Trash", "Deleted Messages"]);
    }

    #[test]
    fn filter_met_kopie() {
        let w_s = eigen_adres(0);
        let w = w_s.as_str();
        let pad = std::env::temp_dir().join(format!("spamfilter-test-{}.sqlite", std::process::id()));
        let _ = std::fs::remove_file(&pad);
        let c = Cache::open(&pad).unwrap();
        let uitz = vec!["INBOX".to_string(), "Junk".to_string()];
        // Bekende klant (beantwoord) op een rare extensie en niet aan ons gericht: blijft staan.
        let mut klant = kop("klant@winkel.shop", Some(&["ander@voorbeeld.nl"]));
        klant.beantwoord = true;
        klant.uid = 10;
        c.voeg_toe("INBOX", &[klant]).unwrap();
        // Iemand naar wie de winkel zelf mailde: bekend.
        let mut verstuurd = kop(w, Some(&["leverancier@fabriek.xyz"]));
        verstuurd.uid = 11;
        c.voeg_toe("Sent Messages", &[verstuurd]).unwrap();
        // Handmatig als spam gemarkeerd domein.
        let mut spam = kop("a@reclame.nl", Some(&[w]));
        spam.spamreden = "handmatig".into();
        spam.uid = 12;
        let mut gmail = kop("spammer@gmail.com", Some(&[w]));
        gmail.spamreden = "handmatig".into();
        gmail.uid = 13;
        c.voeg_toe("Junk", &[spam, gmail]).unwrap();

        let mut nieuw = vec![
            kop("klant@winkel.shop", Some(&["ander@voorbeeld.nl"])),
            kop("leverancier@fabriek.xyz", Some(&[w])),
            kop("b@reclame.nl", Some(&[w])),
            kop("andere.klant@gmail.com", Some(&[w])),
            kop("spammer@gmail.com", Some(&[w])),
            kop("x@cukkar.homes", Some(&[w])),
            kop("y@onbekend.nl", Some(&["iemand@voorbeeld.nl"])),
            kop("z@onbekend.nl", Some(&["iemand@voorbeeld.nl"])),
            kop("oud@cukkar.homes", Some(&[w])),
        ];
        for (i, k) in nieuw.iter_mut().enumerate() {
            k.uid = 100 + i as u32;
        }
        nieuw[7].niet_spam = true;
        nieuw[8].ontvangen -= 3 * 86400;
        let uit = beoordeel(&c, w, &nieuw, "Junk", &uitz).unwrap();
        assert_eq!(uit, vec![(102, "domein"), (104, "handmatig"), (105, "extensie"), (106, "nietaanons")]);
        let _ = std::fs::remove_file(&pad);
    }
}
