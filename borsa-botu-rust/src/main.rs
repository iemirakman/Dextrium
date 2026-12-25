//! ABD hisse botu — günlük al-sat. Kullanım için README.md.
mod ag;
mod alpaca;
mod ayar;
mod dusus;
mod gosterge;
mod haber;
mod ist;
mod model;
mod olaylar;
mod secim;
mod tablo;
mod temel;
mod trader;
mod veri;
mod yahoo;
mod yonetici;

use anyhow::{bail, Context, Result};
use std::{io::Write, path::Path};

/// Ekrana ve logs/ klasöründeki günlük dosyaya yazar.
pub fn yaz(m: &str) {
    println!("{m}");
    let ad = format!("logs/bot_{}.log", chrono::Local::now().format("%Y-%m-%d"));
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(ad) {
        let _ = writeln!(f, "{m}");
    }
}
fn env_oku() {
    for l in std::fs::read_to_string(".env").unwrap_or_default().lines() {
        if let Some((k, v)) = l.trim().split_once('=') {
            if !k.starts_with('#') && std::env::var(k.trim()).is_err() {
                std::env::set_var(k.trim(), v.trim().trim_matches('"'));
            }
        }
    }
}
/// Python botunun hazırladığı veriyi ve modeli kopyalar. Python klasöründe hiçbir şey değişmez.
fn veri_al(kaynak: &Path) -> Result<()> {
    let zorunlu = ["prices_all.parquet", "market.parquet", "sp500.csv", "likit_hisseler.csv"];
    let diger = ["epu.parquet", "temel_gostergeler.parquet", "yonetici_alimlari.parquet", "sektorler.csv", "sec_cik.json"];
    let kopya = |alt: &str, ad: &str, sart: bool| -> Result<()> {
        let k = kaynak.join(alt).join(ad);
        if !k.exists() {
            if sart {
                bail!("{} bulunamadı; Python botunun klasörünü doğru yazdığından emin ol", k.display());
            }
            yaz(&format!("  ! {ad} yok, atlandı"));
            return Ok(());
        }
        std::fs::copy(&k, Path::new(alt).join(ad)).with_context(|| format!("{ad} kopyalanamadı"))?;
        yaz(&format!("  {ad}"));
        Ok(())
    };
    zorunlu.iter().try_for_each(|a| kopya("data", a, true))?;
    diger.iter().try_for_each(|a| kopya("data", a, false))?;
    kopya("models", "model.txt", true)?;
    // Python o sırada yazıyorsa dosya yarım olabilir: açılıyor mu bak
    veri::fiyat_oku(&veri::yol("prices_all.parquet")).context("Fiyat dosyası yarım kopyalanmış olabilir, tekrar dene")?;
    model::Model::oku("models/model.txt")?;
    yaz("Veri ve model hazır.");
    Ok(())
}
fn calis() -> Result<()> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let var = |b: &str| a.iter().any(|x| x == b);
    if let Some(b) = a.iter().skip(1).find(|x| x.starts_with("--") && !["--emir", "--zorla", "--kontrol"].contains(&x.as_str())) {
        bail!("Bilinmeyen seçenek: {b}");
    }
    match a.first().map(|s| s.as_str()) {
        Some("veri-al") => veri_al(Path::new(a.get(1).context("Python botunun klasörünü yaz: veri-al \"C:\\...\\abd-borsa-botu\"")?)),
        Some("sinyal") => trader::sinyal(var("--kontrol")),
        Some("haber") => {
            haber::not_tut();
            Ok(())
        }
        Some("calistir") => trader::calistir(var("--emir"), var("--zorla")),
        Some("surekli") => trader::surekli(var("--emir")),
        _ => {
            println!("Komutlar:\n  veri-al <python klasörü>   veriyi ve modeli kopyala\n  sinyal                     bugünün seçimleri (hesaba bağlanmaz)\n  \
                      haber                      haberleri yapay zekâ ile oku (deneme, sadece not tutar)\n  calistir                   bir günlük çalışma, DENEME (emir yok)\n  calistir --emir            sanal hesaba emir gönder\n  \
                      surekli [--emir]           her işlem günü çalış");
            Ok(())
        }
    }
}
fn main() {
    for d in ["data", "models", "logs", "raporlar"] {
        let _ = std::fs::create_dir_all(d);
    }
    env_oku();
    if let Err(e) = calis() {
        yaz(&format!("HATA: {e:#}"));
        std::process::exit(1);
    }
}
