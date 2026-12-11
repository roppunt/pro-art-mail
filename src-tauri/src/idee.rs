//! Ideeën uit de app (knop "Idee") naar de VPS sturen, waar de rondgang ze ophaalt.
//!
//! Eén HTTPS-verzoek met de TLS-onderdelen die de app al voor IMAP heeft (geen extra HTTP-bibliotheek).
//! De VPS neemt het alleen aan vanaf het winkel-IP en met de sleutel; die sleutel wordt bij het bouwen
//! ingebakken (`PRO_ART_MAIL_IDEE_SLEUTEL`, GitHub-geheim) en staat niet in de openbare code.
//! Er zit geen mailadres in de app.

use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result, anyhow};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio_rustls::rustls::pki_types::ServerName;
use tokio_rustls::rustls::{ClientConfig, RootCertStore};
use tokio_rustls::TlsConnector;

const HOST: &str = "nieuwsbrief.rnlab.nl";
const PAD: &str = "/pro-art-mail-idee";
const SLEUTEL: Option<&str> = option_env!("PRO_ART_MAIL_IDEE_SLEUTEL");

fn sleutel() -> Option<&'static str> {
    SLEUTEL.map(str::trim).filter(|s| s.len() >= 20)
}

/// Zonder sleutel (bv. een eigen testbuild) toont de app de knop niet.
pub fn kan() -> bool {
    sleutel().is_some()
}

pub async fn stuur(gegevens: &serde_json::Value) -> Result<()> {
    let sleutel = sleutel().ok_or_else(|| anyhow!("Ideeën versturen is in deze versie niet ingesteld"))?;
    let lijf = serde_json::to_vec(gegevens)?;
    let mut wortels = RootCertStore::empty();
    wortels.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    let config = ClientConfig::builder().with_root_certificates(wortels).with_no_client_auth();
    let werk = async {
        let tcp = TcpStream::connect((HOST, 443)).await.context("Kan de server niet bereiken")?;
        let mut tls = TlsConnector::from(Arc::new(config)).connect(ServerName::try_from(HOST)?, tcp).await?;
        let kop = format!(
            "POST {PAD} HTTP/1.1\r\nHost: {HOST}\r\nAuthorization: Bearer {sleutel}\r\nContent-Type: application/json\r\n\
             Content-Length: {}\r\nUser-Agent: Pro-Art Mail\r\nConnection: close\r\n\r\n",
            lijf.len()
        );
        tls.write_all(kop.as_bytes()).await?;
        tls.write_all(&lijf).await?;
        tls.flush().await?;
        let mut antwoord = Vec::new();
        // Sommige servers sluiten TLS niet netjes af; wat er dan binnen is, is genoeg.
        let _ = tls.read_to_end(&mut antwoord).await;
        let eerste = String::from_utf8_lossy(&antwoord).lines().next().unwrap_or_default().to_string();
        let code: u16 = eerste.split_whitespace().nth(1).and_then(|c| c.parse().ok()).unwrap_or(0);
        anyhow::Ok(code)
    };
    let code = tokio::time::timeout(Duration::from_secs(20), werk)
        .await
        .map_err(|_| anyhow!("De server reageert niet. Probeer het later nog eens."))??;
    match code {
        200 => Ok(()),
        404 => Err(anyhow!("Ideeën kunnen alleen vanaf het netwerk van de winkel verstuurd worden.")),
        429 => Err(anyhow!("Er zijn vandaag al veel ideeën verstuurd. Probeer het morgen opnieuw.")),
        0 => Err(anyhow!("Geen antwoord van de server. Probeer het later nog eens.")),
        c => Err(anyhow!("Versturen mislukt (code {c}). Probeer het later nog eens.")),
    }
}
