//! Fiyat güncelleme (Yahoo Finance). Temettü ve bölünmeye göre düzeltilmiş fiyat kullanılır.
use crate::{ag, ayar, veri::{self, Bar, Fiyatlar, Gun}, yaz};
use anyhow::{bail, Context, Result};
use chrono::{TimeZone, Timelike, Utc};
use chrono_tz::America::New_York;
use serde_json::Value;
use std::{path::Path, sync::{atomic::{AtomicUsize, Ordering::Relaxed}, Mutex}, time::Duration};

fn coz(v: &Value) -> Option<Vec<Bar>> {
    let r = &v["chart"]["result"][0];
    let q = &r["indicators"]["quote"][0];
    let duz = &r["indicators"]["adjclose"][0]["adjclose"];
    let zaman = r["timestamp"].as_array()?;
    Some(zaman.iter().enumerate().filter_map(|(i, z)| {
        let g = veri::gun(Utc.timestamp_opt(z.as_i64()?, 0).single()?.with_timezone(&New_York).date_naive());
        let ham = q["close"][i].as_f64()?;
        let c = duz[i].as_f64().unwrap_or(ham);
        let k = c / ham;
        let f = |a: &str| q[a][i].as_f64().map_or(f64::NAN, |x| x * k);
        Some((g, f("high"), f("low"), c, q["volume"][i].as_f64().unwrap_or(0.0)))
    }).collect())
}
/// Borsa kapanmadan bugünün fiyatı kesin değildir: son kullanılabilir gün.
fn son_gun() -> Gun {
    let n = Utc::now().with_timezone(&New_York);
    veri::gun(n.date_naive()) - ((n.hour(), n.minute()) < (16, 30)) as i32
}
fn indir(t: &str, bas: Gun) -> Result<Vec<Bar>> {
    let p1 = bas as i64 * 86400;
    let sembol = t.replace('^', "%5E");
    let mut hata = None;
    for d in 0..4u64 {
        let u = format!("https://query{}.finance.yahoo.com/v8/finance/chart/{sembol}?period1={p1}&period2={}&interval=1d&events=div%2Csplit",
                        d % 2 + 1, Utc::now().timestamp());
        match ag::istemci().get(&ag::adres(&u)).set("User-Agent", "Mozilla/5.0").timeout(Duration::from_secs(20)).call() {
            Ok(r) => {
                let v = coz(&r.into_json()?).unwrap_or_default();
                let s = son_gun();
                return Ok(v.into_iter().filter(|b| b.0 <= s).collect());
            }
            Err(ureq::Error::Status(404, _)) => return Ok(vec![]), // borsadan çıkmış
            Err(e) => {
                let bekle = if matches!(e, ureq::Error::Status(429, _)) { 20 * (d + 1) } else { 2 };
                hata = Some(e);
                std::thread::sleep(Duration::from_secs(bekle));
            }
        }
    }
    Err(hata.unwrap()).context(format!("Yahoo: {t}"))
}
/// `sart`: mutlaka gelmesi gerekenler. Boşsa hisselerin çoğunun gelmesi yeterli.
fn guncelle(p: &Path, f: &mut Fiyatlar, hisseler: &[String], sart: &[&str]) -> Result<()> {
    let son = f.values().filter_map(|s| s.gun.last()).max().copied().context("fiyat dosyası boş")?;
    let tam = veri::gun(Utc::now().date_naive()) - (365 * ayar::YIL + 30) as i32;
    let is: Vec<(&String, Gun)> = hisseler.iter().map(|t| (t, if f.contains_key(t) { son - 7 } else { tam })).collect();
    let (sira, sonuc) = (AtomicUsize::new(0), Mutex::new(vec![]));
    let ust_uste = AtomicUsize::new(0);
    std::thread::scope(|s| {
        for _ in 0..4 {
            s.spawn(|| loop {
                let i = sira.fetch_add(1, Relaxed);
                if i >= is.len() || ust_uste.load(Relaxed) >= 20 {
                    break; // üst üste 20 hata: Yahoo ya da internet kapalı, boşuna uğraşma
                }
                if i > 0 && i % 500 == 0 {
                    yaz(&format!("  fiyatlar: {i}/{}", is.len()));
                }
                match indir(is[i].0, is[i].1) {
                    Ok(v) => {
                        ust_uste.store(0, Relaxed);
                        if !v.is_empty() {
                            sonuc.lock().unwrap().push((is[i].0.clone(), v));
                        }
                    }
                    Err(_) => { ust_uste.fetch_add(1, Relaxed); }
                }
            });
        }
    });
    let v = sonuc.into_inner().unwrap();
    let oran = v.len() as f64 / is.len().max(1) as f64;
    let eksik = if sart.is_empty() { oran < ayar::MIN_GUNCEL_ORAN } else { sart.iter().any(|t| !v.iter().any(|x| x.0 == *t)) };
    if eksik {
        // eksik veriyle sıralama yanlış olur: bağlantı hatası gibi davran, sonra tekrar dene
        return Err(anyhow::Error::new(std::io::Error::other("Yahoo cevap vermiyor"))
            .context(format!("Fiyatların sadece %{:.0}'i geldi, bu veriyle işlem yapılmaz", oran * 100.0)));
    }
    for (t, b) in v {
        f.entry(t).or_default().birlestir(&b);
    }
    veri::fiyat_yaz(p, f)
}
pub fn piyasa_guncelle() -> Result<()> {
    let p = veri::yol("market.parquet");
    let mut f = veri::fiyat_oku(&p)?;
    let t: Vec<String> = f.keys().cloned().collect();
    guncelle(&p, &mut f, &t, &["SPY", "^VIX"])
}
/// Tüm hisselerin fiyatlarını günceller.
pub fn hisse_guncelle(f: &mut Fiyatlar) -> Result<()> {
    let t = veri::evren()?;
    if t.is_empty() {
        bail!("likit_hisseler.csv / sp500.csv boş; önce 'veri-al' çalıştır");
    }
    guncelle(&veri::yol("prices_all.parquet"), f, &t, &[])
}
/// Sadece eldeki birkaç hisse (düşüş cebinin günlük kontrolü). Diske yazılmaz: yazılsaydı diğer hisselerin
/// eksik günleri atlanmış olurdu. Gelmeyen hisse (borsadan çıkmış olabilir) o gün kontrol edilmez.
pub fn eldekileri_guncelle(f: &mut Fiyatlar) {
    f.retain(|_, s| !s.gun.is_empty());
    for (t, s) in f.iter_mut() {
        match indir(t, s.gun[s.gun.len() - 1] - 7) {
            Ok(v) if !v.is_empty() => s.birlestir(&v),
            _ => yaz(&format!("  ! {t} fiyatı alınamadı, bugün kontrol edilemedi")),
        }
    }
}
#[cfg(test)]
mod testler {
    #[test]
    fn duzeltilmis_fiyat() {
        let v = serde_json::json!({"chart":{"result":[{"timestamp":[1766500200],"indicators":{
            "quote":[{"high":[110.0],"low":[90.0],"close":[100.0],"volume":[5]}],"adjclose":[{"adjclose":[50.0]}]}}]}});
        let b = super::coz(&v).unwrap()[0];
        assert_eq!((b.1, b.2, b.3, b.4), (55.0, 45.0, 50.0, 5.0));
        assert_eq!(crate::veri::tarih(b.0).to_string(), "2025-12-23");
    }
}
