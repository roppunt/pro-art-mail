#!/usr/bin/env python3
"""Ontvangt ideeën uit Pro-Art Mail (knop "Idee") en zet ze als bestand klaar voor de rondgang.

Draait op de VPS als dienst `pro-art-mail-idee` op 127.0.0.1:3660, achter Caddy op
https://nieuwsbrief.rnlab.nl/pro-art-mail-idee (alleen vanaf het winkel-IP, zie Caddyfile).
Daarnaast een sleutel (Authorization: Bearer …) in /opt/pro-art-mail-idee/sleutel (600).

Elk idee wordt `inbox/<tijd>-<willekeurig>.json`. De rondgang op de pc haalt ze via ssh op en
verplaatst ze naar `verwerkt/`. Geen mail, geen database.

Grenzen: verzoek max. 20 kB, tekst max. 5.000 tekens, max. 30 ideeën per dag.
"""
import hmac, json, os, secrets, sys
from datetime import datetime
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

BASIS = Path(os.environ.get("IDEE_MAP", "/opt/pro-art-mail-idee"))
INBOX, VERWERKT = BASIS / "inbox", BASIS / "verwerkt"
POORT = 3660
MAX_BYTES, MAX_TEKST, MAX_PER_DAG = 20_000, 5_000, 30
VELDEN = {"naam": 100, "account": 200, "pc": 100, "versie": 30}


def sleutel():
    return (BASIS / "sleutel").read_text().strip()


def vandaag_aantal():
    dag = datetime.now().strftime("%Y%m%d")
    return sum(1 for m in (INBOX, VERWERKT) if m.exists() for f in m.iterdir() if f.name.startswith(dag))


class Ontvanger(BaseHTTPRequestHandler):
    server_version = "idee"
    sys_version = ""

    def antwoord(self, code, tekst):
        lijf = json.dumps({"ok": code == 200, "melding": tekst}).encode()
        self.send_response(code)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(lijf)))
        self.end_headers()
        self.wfile.write(lijf)

    def do_POST(self):
        verwacht = f"Bearer {sleutel()}"
        if not hmac.compare_digest(self.headers.get("Authorization", "").encode(), verwacht.encode()):
            return self.antwoord(401, "geen toegang")
        lengte = int(self.headers.get("Content-Length") or 0)
        if lengte <= 0 or lengte > MAX_BYTES:
            return self.antwoord(413, "te groot")
        try:
            data = json.loads(self.rfile.read(lengte))
        except (ValueError, UnicodeDecodeError):
            return self.antwoord(400, "geen geldige gegevens")
        tekst = str(data.get("tekst", "")).strip()
        if not tekst:
            return self.antwoord(400, "leeg idee")
        if vandaag_aantal() >= MAX_PER_DAG:
            return self.antwoord(429, "vandaag al te veel ideeën ontvangen")
        idee = {"ontvangen": datetime.now().isoformat(timespec="seconds"), "tekst": tekst[:MAX_TEKST]}
        for veld, max_lengte in VELDEN.items():
            idee[veld] = str(data.get(veld, "")).strip()[:max_lengte]
        naam = f"{datetime.now():%Y%m%d-%H%M%S}-{secrets.token_hex(4)}.json"
        tijdelijk = INBOX / f".{naam}"
        tijdelijk.write_text(json.dumps(idee, ensure_ascii=False, indent=1))
        tijdelijk.replace(INBOX / naam)
        print(f"idee ontvangen: {naam}", flush=True)
        self.antwoord(200, "ontvangen")

    def do_GET(self):
        self.antwoord(404, "niet gevonden")

    def log_message(self, fmt, *args):
        # Geen IP-adressen of inhoud in het journaal; alleen de statusregel.
        print(f"{self.command} {args[1] if len(args) > 1 else ''}", flush=True)


if __name__ == "__main__":
    INBOX.mkdir(parents=True, exist_ok=True)
    VERWERKT.mkdir(parents=True, exist_ok=True)
    sleutel()  # stopt meteen als de sleutel ontbreekt
    ThreadingHTTPServer(("127.0.0.1", POORT), Ontvanger).serve_forever()
