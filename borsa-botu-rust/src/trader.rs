//! Günlük çalışma: hesabı oku → zarar-kes → gerekiyorsa cepleri yenile → hedefe göre al/sat.
//! DİKKAT: bot, bağlı Alpaca hesabındaki TÜM pozisyonları yönetir. Python botuyla aynı hesapta kullanma.
use crate::{alpaca::Alpaca, ayar::*, dusus, gosterge, haber, model::Model, olaylar, secim, tablo::Tablo, temel::Temel,
            veri::{self, gun_oku, Gun}, yahoo, yaz, yonetici::Yonetici};
use anyhow::{bail, Context, Result};
use chrono::{Datelike, Timelike, Utc};
use chrono_tz::{America::New_York, Europe::Istanbul};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::{path::Path, time::Duration};

const DURUM: &str = "logs/state.json";
type Pay = BTreeMap<String, f64>;

#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
struct Durum {
    trade_base: Pay,
    uzun: Pay,
    potansiyel: Pay,
    dusus: BTreeMap<String, dusus::Pozisyon>,
    trade_tarih: Option<String>,
    uzun_tarih: Option<String>,
    durduruldu: Option<String>,
    son_calisma: Option<String>,
}
impl Durum {
    fn oku() -> Result<Option<Durum>> {
        if !Path::new(DURUM).exists() {
            return Ok(None);
        }
        Ok(Some(serde_json::from_str(&std::fs::read_to_string(DURUM)?).context("logs/state.json bozuk")?))
    }
    fn yaz(&self) -> Result<()> {
        std::fs::write("logs/state.tmp", serde_json::to_string_pretty(self)?)?;
        Ok(std::fs::rename("logs/state.tmp", DURUM)?)
    }
}
/// İki tarih arasında geçen işlem günü (hafta sonu ve tatiller hariç).
fn islem_gunu(son: Gun, bugun: Gun) -> i64 {
    (son..bugun).filter(|g| {
        let d = veri::tarih(*g);
        d.weekday().number_from_monday() < 6 && !TATILLER.contains(&d.to_string().as_str())
    }).count() as i64
}
fn gerekli(tarih: &Option<String>, bugun: Gun, her: i64) -> bool {
    tarih.as_deref().and_then(gun_oku).is_none_or(|g| islem_gunu(g, bugun) >= her)
}
fn adim(m: &str) {
    yaz(&format!("[{}] {m}...", Utc::now().with_timezone(&Istanbul).format("%H:%M:%S")));
}
fn puanli(t: &Tablo, y: &Yonetici, canli: bool) -> Result<Tablo> {
    let m = Model::oku("models/model.txt")?;
    let p = m.puanla(t)?;
    let mut t = t.clone();
    t.koy("score", p);
    let mut t = t.sec(&crate::tablo::azalan(t.al("score")));
    if canli {
        let ilk: Vec<String> = t.hisse.iter().take(60).cloned().collect();
        y.canli(&ilk).ekle(&mut t);
    }
    Ok(t)
}

/// Seçimleri hesaplar ve gösterir; hesaba bağlanmaz. `kontrol`: indirme ve canlı veri yok, Python ile karşılaştırma dosyası yazar.
pub fn sinyal(kontrol: bool) -> Result<()> {
    let mut f = veri::fiyat_oku(&veri::yol("prices_all.parquet"))?;
    if !kontrol {
        adim("fiyatlar güncelleniyor");
        yahoo::hisse_guncelle(&mut f)?;
        yahoo::piyasa_guncelle()?;
        olaylar::epu_guncelle()?;
        adim("haberler okunuyor");
        haber::not_tut();
    }
    let (p, epu, ol, tm, yn) = (veri::piyasa_oku(&f)?, veri::epu_oku()?, olaylar::olay_listesi()?, Temel::oku()?, Yonetici::oku()?);
    let r = gosterge::rejim(&p, &epu, &ol);
    adim("göstergeler hesaplanıyor");
    let t = puanli(&gosterge::trade(&f, &p, &r, &epu, &ol, &veri::sektorler()?, &tm, &yn), &yn, !kontrol)?;
    let s = secim::trade(&t);
    let mut u = gosterge::uzun(&f, &p, &tm, &yn);
    if !kontrol {
        uzun_canli(&mut u, &yn);
    }
    let (uz, pt) = (secim::uzun(&u, UZUN_N), secim::potansiyel(&u, POT_N));
    let d = dusus::tablo(&f, &p, &r, &tm, &yn, &[]);
    let (a, _) = dusus::adaylar(&d, &HashMap::new(), false);
    yaz(&format!("Veri günü: {} | {} hisse puanlandı", veri::tarih(t.gun), t.len()));
    yaz(&format!("[TRADE] beta {:.2}: {}", secim::ort_beta(&s), s.hisse.join(", ")));
    yaz(&format!("[UZUN VADE] {}", uz.join(", ")));
    yaz(&format!("[POTANSİYEL] {}", pt.join(", ")));
    yaz(&format!("[DÜŞÜŞTE ALIM ADAYI] {}", if a.len() == 0 { "yok".into() } else { a.hisse.join(", ") }));
    if kontrol {
        let m = Model::oku("models/model.txt")?;
        let mut w = csv::Writer::from_path("raporlar/kontrol_gostergeler.csv")?;
        w.write_record(["ticker", "score"].into_iter().chain(m.ozellikler.iter().map(|s| s.as_str())))?;
        for i in 0..t.len() {
            let mut k = vec![t.hisse[i].clone(), t.d("score", i).to_string()];
            k.extend(m.ozellikler.iter().map(|o| t.d(o, i).to_string()));
            w.write_record(k)?;
        }
        w.flush()?;
        std::fs::write("raporlar/kontrol_secimler.json", serde_json::to_string_pretty(&serde_json::json!({
            "gun": veri::tarih(t.gun).to_string(), "trade": s.hisse, "uzun": uz, "potansiyel": pt, "dusus": a.hisse
        }))?)?;
    }
    Ok(())
}
fn uzun_canli(u: &mut Tablo, y: &Yonetici) {
    let mut a = secim::uzun(u, UZUN_N * 2);
    a.extend(secim::potansiyel(u, POT_N * 2));
    a.sort();
    a.dedup();
    y.canli(&a).ekle(u);
}

/// Bir günlük iş. `emir=false` iken hiçbir emir gönderilmez ve durum kaydedilmez.
pub fn calistir(emir: bool, zorla: bool) -> Result<()> {
    let al = Alpaca::yeni()?;
    let (acik, sonraki) = al.acik_mi()?;
    if !acik && (emir || !zorla) {
        yaz(&format!("Piyasa kapalı. Sonraki açılış: {sonraki}"));
        return Ok(());
    }
    let (deger, dunku) = al.hesap()?;
    let pozisyon: BTreeMap<String, (f64, f64)> = al.pozisyonlar()?.into_iter().map(|p| (p.hisse, (p.deger, p.kar))).collect();
    let kayit = Durum::oku()?;
    if emir && kayit.is_none() && !pozisyon.is_empty() {
        bail!("Bu hesapta botun açmadığı {} pozisyon var (Python botunun hesabı olabilir). Emir gönderilmedi. \
               Rust botu için ayrı bir Alpaca sanal hesabı aç ve .env'e onun anahtarlarını yaz.", pozisyon.len());
    }
    let mut d = kayit.unwrap_or_default();
    yaz(&format!("Hesap: ${deger:.0} (SANAL){}", if emir { "" } else { " | DENEME: emir gönderilmez" }));

    if dunku > 0.0 && deger / dunku - 1.0 < -GUNLUK_SIGORTA {
        yaz("!! Günlük kayıp limiti aşıldı → tüm pozisyonlar kapatılıyor, bot duruyor.");
        if emir {
            d.durduruldu = Some(Utc::now().to_rfc3339());
            d.yaz()?;
            al.hepsini_kapat()?;
        }
        return Ok(());
    }
    if d.durduruldu.is_some() {
        yaz("Bot kayıp sigortasıyla durdu. Devam için logs/state.json içindeki 'durduruldu' değerini null yap.");
        return Ok(());
    }

    let mut stop: HashSet<String> = HashSet::new();
    for (h, (_, kar)) in &pozisyon {
        for (ad, cep, sinir) in [("trade", &mut d.trade_base, TRADE_STOP), ("uzun", &mut d.uzun, UZUN_STOP),
                                 ("potansiyel", &mut d.potansiyel, POT_STOP)] {
            if *kar < -sinir && cep.remove(h).is_some() {
                yaz(&format!("  ZARAR-KES ({ad}) {h}: {:.1}%", kar * 100.0));
                stop.insert(h.clone());
            }
        }
    }

    let bugun = Utc::now().with_timezone(&New_York).date_naive();
    let bg = veri::gun(bugun);
    let trade_gun = zorla || d.trade_base.is_empty() || gerekli(&d.trade_tarih, bg, TRADE_GUN);
    let uzun_gun = zorla || d.uzun.is_empty() || gerekli(&d.uzun_tarih, bg, UZUN_GUN);

    if trade_gun || uzun_gun || !d.dusus.is_empty() {
        let mut f = veri::fiyat_oku(&veri::yol("prices_all.parquet"))?;
        adim("fiyatlar güncelleniyor");
        if trade_gun || uzun_gun {
            yahoo::hisse_guncelle(&mut f)?;
        } else {
            f.retain(|t, _| d.dusus.contains_key(t));
            yahoo::eldekileri_guncelle(&mut f);
        }
        yahoo::piyasa_guncelle()?;
        olaylar::epu_guncelle()?;
        adim("haberler taranıyor");
        olaylar::haber_tara(&al)?;
        haber::not_tut();
        let (p, epu, ol, tm, yn) = (veri::piyasa_oku(&f)?, veri::epu_oku()?, olaylar::olay_listesi()?, Temel::oku()?, Yonetici::oku()?);
        let r = gosterge::rejim(&p, &epu, &ol);

        if trade_gun {
            adim("trade: puanlar hesaplanıyor");
            let t = puanli(&gosterge::trade(&f, &p, &r, &epu, &ol, &veri::sektorler()?, &tm, &yn), &yn, true)?;
            let s = secim::trade(&t.suz(|i| !stop.contains(&t.hisse[i])));
            if s.len() == 0 {
                bail!("Trade için hiç hisse seçilemedi (veri eksik olabilir), işlem yapılmadı");
            }
            d.trade_base = secim::paylar(&s);
            d.trade_tarih = Some(bugun.to_string());
            yaz(&format!("[TRADE] veri {} | beta {:.2}: {}", veri::tarih(t.gun), secim::ort_beta(&s), s.hisse.join(", ")));
        }
        if uzun_gun {
            adim("uzun vade + potansiyel hesaplanıyor");
            let mut u = gosterge::uzun(&f, &p, &tm, &yn);
            uzun_canli(&mut u, &yn);
            let kalan = |v: Vec<String>| v.into_iter().filter(|h| !stop.contains(h)).collect::<Vec<_>>();
            let (uz, pt) = (kalan(secim::uzun(&u, UZUN_N)), kalan(secim::potansiyel(&u, POT_N)));
            yaz(&format!("[UZUN VADE] {}: {}", uz.len(), uz.join(", ")));
            yaz(&format!("[POTANSİYEL] {}: {}", pt.len(), pt.join(", ")));
            if !uz.is_empty() {
                d.uzun = uz.into_iter().map(|h| (h, UZUN_PAY / UZUN_N as f64)).collect();
            }
            d.potansiyel = pt.into_iter().map(|h| (h, POT_PAY / POT_N as f64)).collect();
            d.uzun_tarih = Some(bugun.to_string());
        }
        if trade_gun || !d.dusus.is_empty() {
            let elde: Vec<String> = d.dusus.keys().cloned().collect();
            let mut t = dusus::tablo(&f, &p, &r, &tm, &yn, &elde);
            for h in &elde {
                let Some(i) = t.bul(h) else { continue };
                let poz = d.dusus.get_mut(h).unwrap();
                let px = t.d("close", i);
                poz.maxpx = poz.maxpx.max(px);
                if let Some(s) = dusus::satis(poz, &t, i) {
                    yaz(&format!("  [DÜŞÜŞ] SAT {h}: {s}"));
                    d.dusus.remove(h);
                    stop.insert(h.clone());
                } else if trade_gun && dusus::kademe(poz, px) {
                    yaz(&format!("  [DÜŞÜŞ] KADEME {h}: %{:.0} dolu", poz.w * 100.0));
                }
            }
            if trade_gun && d.dusus.len() < DUSUS_N && t.len() > 0 {
                let mut haber = HashMap::new();
                if t.d("spy_above_200", 0) == 0.0 {
                    let on: Vec<String> = dusus::adaylar(&t, &haber, true).0.hisse.into_iter().take(15).collect();
                    yn.canli(&on).ekle(&mut t);
                    haber = on.into_iter().filter_map(|h| olaylar::olumlu_haber(&al, &h).map(|b| (h, b))).collect();
                }
                let (a, neden) = dusus::adaylar(&t, &haber, false);
                for i in 0..a.len() {
                    let h = &a.hisse[i];
                    if d.dusus.len() >= DUSUS_N || d.dusus.contains_key(h) || stop.contains(h) {
                        continue;
                    }
                    let px = a.d("close", i);
                    yaz(&format!("  [DÜŞÜŞ] AL {h}: 5 yılda {:.0} kat, zirveden {:.0}% | {}", a.d("gain5y", i) + 1.0,
                                 a.d("dd", i) * 100.0, neden[i]));
                    d.dusus.insert(h.clone(), dusus::Pozisyon {
                        entry: px, first: px, w: 1.0 / 3.0, entry_date: bugun.to_string(), target: a.d("peak", i), maxpx: px,
                        neden: neden[i].clone(), tries: 0, done: false,
                    });
                }
            }
        }
    }
    yaz(&format!("[DÜŞÜŞ] {}/{DUSUS_N} pozisyon", d.dusus.len()));

    let hedef = hedefler(&d, deger);
    d.son_calisma = Some(bugun.to_string());
    if emir {
        d.yaz()?; // emirlerden önce: yarıda kesilirse bir sonraki gün hesap bu hedefe göre düzeltilir
    }
    uygula(&al, &pozisyon, &hedef, emir)
}
/// Dört cebin payını birleştirir: hisse → hedef dolar. Düşüş/potansiyel cebinin boş parası uzun vadede bekler.
fn hedefler(d: &Durum, deger: f64) -> Pay {
    let dolu: f64 = d.dusus.values().map(|p| p.w).sum();
    let bos = DUSUS_PAY * (DUSUS_N as f64 - dolu) / DUSUS_N as f64
        + POT_PAY * (POT_N - d.potansiyel.len().min(POT_N)) as f64 / POT_N as f64;
    let mut h = Pay::new();
    let mut ekle = |t: &String, w: f64| *h.entry(t.clone()).or_default() += w * deger;
    d.trade_base.iter().for_each(|(t, w)| ekle(t, w * TRADE_PAY));
    d.uzun.iter().for_each(|(t, w)| ekle(t, w * (1.0 + bos / UZUN_PAY)));
    d.potansiyel.iter().for_each(|(t, w)| ekle(t, *w));
    d.dusus.iter().for_each(|(t, p)| ekle(t, DUSUS_PAY / DUSUS_N as f64 * p.w));
    h
}
fn uygula(al: &Alpaca, poz: &BTreeMap<String, (f64, f64)>, hedef: &Pay, emir: bool) -> Result<()> {
    let mut is: Vec<(&str, &String, f64)> = vec![];
    for (h, (var, _)) in poz {
        let t = hedef.get(h).copied().unwrap_or(0.0);
        if t == 0.0 {
            is.push(("SAT", h, *var));
        } else if var - t > MIN_ISLEM_USD.max(t * SAPMA) {
            is.push(("AZALT", h, var - t));
        }
    }
    let satis = is.len();
    for (h, t) in hedef {
        let var = poz.get(h).map_or(0.0, |p| p.0);
        if t - var > MIN_ISLEM_USD.max(if var > 0.0 { t * SAPMA } else { 0.0 }) {
            is.push(("AL", h, t - var));
        }
    }
    if is.is_empty() {
        yaz("  Bugün işlem gerekmiyor.");
    }
    let yeni = !Path::new("logs/islemler.csv").exists();
    let mut w = csv::Writer::from_writer(std::fs::OpenOptions::new().create(true).append(true).open("logs/islemler.csv")?);
    if yeni {
        w.write_record(["zaman", "islem", "hisse", "tutar_usd", "sonuc"])?;
    }
    for (i, (tur, h, usd)) in is.iter().enumerate() {
        if emir && i == satis && satis > 0 {
            std::thread::sleep(Duration::from_secs(3)); // satışlar gerçekleşsin
        }
        let sonuc = if !emir { "deneme".to_string() } else {
            match match *tur { "SAT" => al.kapat(h), t => al.emir(h, *usd, t == "AL") } {
                Ok(()) => "gonderildi".into(),
                Err(e) => format!("HATA {e}"),
            }
        };
        yaz(&format!("  {tur:<6} {h:<6} ${usd:.0}  {sonuc}"));
        w.write_record([&Utc::now().with_timezone(&New_York).format("%Y-%m-%d %H:%M").to_string(), *tur, h.as_str(),
                        &format!("{usd:.2}"), &sonuc])?;
    }
    Ok(w.flush()?)
}

/// Her işlem günü New York 10:00'da bir kez çalışır.
pub fn surekli(emir: bool) -> Result<()> {
    yaz(&format!("Sürekli mod{}: her işlem günü New York {:02}:{:02}. Durdurmak için Ctrl+C.",
                 if emir { "" } else { " (DENEME, emir yok)" }, SAAT.0, SAAT.1));
    let (mut bitti, mut hata) = (None, 0);
    loop {
        let n = Utc::now().with_timezone(&New_York);
        let g = n.date_naive();
        if g.weekday().number_from_monday() < 6 && (n.hour(), n.minute()) >= SAAT && bitti != Some(g) {
            match calistir(emir, false) {
                Ok(()) => {
                    yaz("Bugünkü iş bitti.");
                    (bitti, hata) = (Some(g), 0);
                }
                Err(e) => {
                    hata += 1;
                    let bag = crate::ag::baglanti_hatasi(&e);
                    yaz(&format!("HATA: {e:#}"));
                    if bag && hata < 12 {
                        yaz(&format!("Bağlantı sorunu, 5 dk sonra tekrar denenecek ({hata}/12)."));
                        std::thread::sleep(Duration::from_secs(240));
                    } else {
                        yaz("Bugün için bırakıldı, yarın tekrar denenecek.");
                        (bitti, hata) = (Some(g), 0);
                    }
                }
            }
        }
        std::thread::sleep(Duration::from_secs(60));
    }
}

#[cfg(test)]
mod testler {
    use super::*;
    #[test]
    fn islem_gunleri() {
        let g = |s| gun_oku(s).unwrap();
        assert_eq!(islem_gunu(g("2026-12-22"), g("2026-12-30")), 5); // 25 Aralık tatil
        assert_eq!(islem_gunu(g("2026-12-15"), g("2027-01-15")), 21);
    }
    #[test]
    fn hedef_toplami_yuzde_yuz() {
        let pay = |n: usize, w: f64, on: &str| (0..n).map(|i| (format!("{on}{i}"), w)).collect::<Pay>();
        let mut d = Durum { trade_base: pay(20, 0.05, "T"), uzun: pay(25, UZUN_PAY / 25.0, "U"),
                            potansiyel: pay(6, POT_PAY / 15.0, "P"), ..Default::default() };
        d.dusus.insert("D".into(), dusus::Pozisyon { entry: 1.0, first: 1.0, w: 1.0 / 3.0, entry_date: "2026-12-01".into(),
            target: 2.0, maxpx: 1.0, neden: String::new(), tries: 0, done: false });
        assert!((hedefler(&d, 1000.0).values().sum::<f64>() - 1000.0).abs() < 1e-6);
    }
}
