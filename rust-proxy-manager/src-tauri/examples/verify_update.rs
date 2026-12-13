//! Verify a built updater artifact without downloading or installing it.
use base64::{engine::general_purpose::STANDARD, Engine};
use minisign_verify::{PublicKey, Signature};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let config = std::fs::read_to_string(args.next().ok_or("Missing tauri.conf.json path")?)?;
    let config: serde_json::Value = serde_json::from_str(&config)?;
    let artifact = args.next().ok_or("Missing installer path")?;
    let signature = std::fs::read_to_string(format!("{artifact}.sig"))?;
    let key = String::from_utf8(
        STANDARD.decode(
            config["plugins"]["updater"]["pubkey"]
                .as_str()
                .ok_or("Missing public key")?,
        )?,
    )?;
    let signature = String::from_utf8(STANDARD.decode(signature.trim())?)?;
    let key = PublicKey::decode(&key)?;
    let signature = Signature::decode(&signature)?;
    let bytes = std::fs::read(artifact)?;
    key.verify(&bytes, &signature, false)?;
    let mut tampered = bytes;
    *tampered.first_mut().ok_or("Empty artifact")? ^= 1;
    if key.verify(&tampered, &signature, false).is_ok() {
        return Err("Tampered artifact was accepted".into());
    }
    println!("Updater signature verified; modified artifact correctly rejected.");
    Ok(())
}
