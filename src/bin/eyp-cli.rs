//! Komut satırı sürümü (arayüzsüz kullanım ve otomasyon için).
//!
//!   eyp-cli liste   <pkcs11-kütüphanesi>
//!   eyp-cli olustur <belge.json> --surucu <pkcs11-kütüphanesi> [--imza N] [--muhur N] [-o cikti.eyp]
//!   eyp-cli dogrula <paket.eyp>
//!
//! PIN, EYP_PIN (ve mühür farklı token'daysa EYP_MUHUR_PIN) ortam değişkeninden okunur.

use eyp::model::Belge;
use eyp::{paket, token::Token};
use std::path::{Path, PathBuf};

fn secenek(a: &[String], ad: &str) -> Option<String> {
    a.iter().position(|x| x == ad).and_then(|i| a.get(i + 1).cloned())
}

fn calistir(a: &[String]) -> Result<i32, String> {
    match (a.first().map(String::as_str), a.get(1)) {
        (Some("liste"), Some(surucu)) => {
            for (i, s) in Token::ac(Path::new(surucu))?.sertifikalar()?.iter().enumerate() {
                println!("[{i}] {}", s.etiket());
            }
            Ok(0)
        }
        (Some("olustur"), Some(json)) => {
            let surucu = secenek(a, "--surucu").ok_or("--surucu <pkcs11-kütüphanesi> zorunludur.")?;
            let metin = std::fs::read_to_string(json).map_err(|e| format!("{json}: {e}"))?;
            let belge: Belge = serde_json::from_str(&metin).map_err(|e| format!("{json}: {e}"))?;
            let kok = Path::new(json).parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new(".")).to_path_buf();
            let sira = |ad: &str| secenek(a, ad).and_then(|s| s.parse::<usize>().ok()).unwrap_or(0);
            let pin = std::env::var("EYP_PIN").map_err(|_| "EYP_PIN ortam değişkeni tanımlı değil.")?;
            let muhur_pin = std::env::var("EYP_MUHUR_PIN").unwrap_or_else(|_| pin.clone());

            let token = Token::ac(Path::new(&surucu))?;
            let liste = token.sertifikalar()?;
            let sec = |i: usize| liste.get(i).ok_or(format!("{i} numaralı sertifika yok ('liste' komutuna bakın)."));
            let (imza_s, muhur_s) = (sec(sira("--imza"))?, sec(sira("--muhur"))?);
            println!("İmza : {}\nMühür: {}", imza_s.etiket(), muhur_s.etiket());
            let mut imza = token.imzaci(imza_s, &pin)?;
            let mut muhur = token.imzaci(muhur_s, &muhur_pin)?;
            let s = paket::olustur(&belge, &kok, &mut imza, &mut muhur, &mut |m| println!("{m}"))?;
            for u in &s.uyarilar {
                println!("UYARI: {u}");
            }
            let cikti = secenek(a, "-o").map(PathBuf::from).unwrap_or_else(|| kok.join(format!("{}.eyp", s.belge_id)));
            std::fs::write(&cikti, &s.eyp).map_err(|e| format!("{}: {e}", cikti.display()))?;
            println!("Paket yazıldı: {}", cikti.display());
            Ok(0)
        }
        (Some("dogrula"), Some(dosya)) => {
            let veri = std::fs::read(dosya).map_err(|e| format!("{dosya}: {e}"))?;
            let (hatalar, bilgiler) = paket::dogrula(&veri);
            bilgiler.iter().for_each(|b| println!("{b}"));
            hatalar.iter().for_each(|h| println!("HATA: {h}"));
            println!("Sonuç: {}", if hatalar.is_empty() { "Yapı ve özetler tutarlı (imza/mühür sertifikaları doğrulanmadı)." } else { "GEÇERSİZ" });
            Ok(if hatalar.is_empty() { 0 } else { 1 })
        }
        _ => {
            eprintln!("Kullanım:\n  eyp-cli liste <pkcs11-kütüphanesi>\n  eyp-cli olustur <belge.json> --surucu <pkcs11-kütüphanesi> [--imza N] [--muhur N] [-o cikti.eyp]\n  eyp-cli dogrula <paket.eyp>\nPIN: EYP_PIN (ve gerekirse EYP_MUHUR_PIN) ortam değişkeni.");
            Ok(2)
        }
    }
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    std::process::exit(match calistir(&a) {
        Ok(k) => k,
        Err(e) => {
            eprintln!("HATA: {e}");
            2
        }
    });
}
