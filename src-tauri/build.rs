fn main() {
    // Sleutel voor de knop "Idee" (zie src/idee.rs); staat bewust niet in de (openbare) code.
    println!("cargo:rerun-if-env-changed=PRO_ART_MAIL_IDEE_SLEUTEL");
    tauri_build::build()
}
