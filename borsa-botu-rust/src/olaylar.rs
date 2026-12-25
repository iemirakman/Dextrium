//! Siyasi olaylar, belirsizlik endeksi (EPU) ve haber taraması.
use crate::{alpaca::Alpaca, ag, ist, veri::{self, Gun}, yaz};
use anyhow::{bail, Result};
use chrono::Utc;
use std::collections::BTreeMap;

pub const TURLER: [&str; 6] = ["ticaret", "jeopolitik", "para", "maliye", "secim", "kriz"];
const YARI_OMUR: f64 = 10.0;
const TEPKI_GUN: usize = 5;

/// (tarih, tür, yön)
const OLAYLAR: &[(&str, &str, f64)] = &[
    ("2016-06-24", "jeopolitik", -1.0), // Brexit referandum sonucu
    ("2016-11-09", "secim", 0.0), // Trump 2016 seçimini kazandı
    ("2017-12-20", "maliye", 1.0), // Vergi reformu (TCJA) Kongre'den geçti
    ("2018-03-01", "ticaret", -1.0), // Çelik/alüminyum gümrük vergisi duyurusu
    ("2018-03-22", "ticaret", -1.0), // Çin'e 50 milyar $ gümrük vergisi kararı
    ("2018-07-06", "ticaret", -1.0), // ABD-Çin vergileri yürürlükte
    ("2018-12-24", "maliye", -1.0), // Hükümet kapanması + Fed baskısı satışı
    ("2019-05-06", "ticaret", -1.0), // Çin vergi artışı tweeti
    ("2019-07-31", "para", 1.0), // Fed 2008'den beri ilk faiz indirimi
    ("2019-08-05", "ticaret", -1.0), // Yuan devalüasyonu / kur manipülatörü
    ("2020-01-03", "jeopolitik", -1.0), // Süleymani operasyonu
    ("2020-01-15", "ticaret", 1.0), // ABD-Çin Faz 1 anlaşması
    ("2020-03-16", "kriz", -1.0), // COVID: Fed acil faiz sıfırlama
    ("2020-03-27", "maliye", 1.0), // CARES teşvik paketi imzalandı
    ("2020-11-04", "secim", 0.0), // 2020 başkanlık seçimi
    ("2021-01-06", "secim", 0.0), // Kongre baskını
    ("2021-03-11", "maliye", 1.0), // American Rescue Plan imzalandı
    ("2022-02-24", "jeopolitik", -1.0), // Rusya Ukrayna'yı işgal etti
    ("2022-03-16", "para", -1.0), // Fed faiz artırım döngüsü başladı
    ("2022-06-15", "para", -1.0), // Fed 75 bp artırım
    ("2022-08-16", "maliye", 0.0), // Enflasyon Azaltma Yasası
    ("2023-03-10", "kriz", -1.0), // SVB iflası
    ("2023-06-01", "maliye", 1.0), // Borç tavanı anlaşması Senato'dan geçti
    ("2023-08-02", "maliye", -1.0), // Fitch ABD notunu düşürdü
    ("2023-10-09", "jeopolitik", -1.0), // İsrail-Hamas savaşı
    ("2024-09-18", "para", 1.0), // Fed indirim döngüsü başladı (50 bp)
    ("2024-11-06", "secim", 1.0), // Trump 2024 seçimini kazandı
    ("2025-01-20", "secim", 0.0), // Trump yemin etti
    ("2025-02-03", "ticaret", -1.0), // Kanada/Meksika/Çin gümrük vergileri
    ("2025-04-03", "ticaret", -1.0), // 'Kurtuluş Günü' gümrük vergileri
    ("2025-04-09", "ticaret", 1.0), // 90 günlük vergi erteleme
    ("2025-05-12", "ticaret", 1.0), // ABD-Çin Cenevre vergi indirimi
    ("2025-07-04", "maliye", 0.0), // 'One Big Beautiful Bill' imzalandı
    ("2025-10-01", "maliye", -1.0), // Federal hükümet kapanması başladı
    ("2025-10-10", "ticaret", -1.0), // Çin'e %100 vergi tehdidi
];

pub struct Olay {
    pub gun: Gun,
    pub tur: usize,
    pub yon: f64,
}
fn tur_no(s: &str) -> Option<usize> {
    TURLER.iter().position(|t| *t == if s == "seçim" { "secim" } else { s })
}
pub fn olay_listesi() -> Result<Vec<Olay>> {
    let mut v: Vec<Olay> = OLAYLAR.iter()
        .map(|(g, t, y)| Olay { gun: veri::gun_oku(g).unwrap(), tur: tur_no(t).unwrap(), yon: *y }).collect();
    for r in veri::csv_oku("canli_olaylar.csv")? {
        if let (Some(gun), Some(tur)) = (veri::gun_oku(&r["date"]), tur_no(&r["category"])) {
            v.push(Olay { gun, tur, yon: r["direction"].parse().unwrap_or(0.0) });
        }
    }
    v.sort_by_key(|o| o.gun);
    Ok(v)
}
/// Olayı ilk işlem gününe oturtur; bugünün olayı son veri gününe yazılır.
fn konum(takvim: &[Gun], o: &Olay) -> Option<usize> {
    let p = takvim.partition_point(|&g| g < o.gun);
    if p < takvim.len() {
        Some(p)
    } else {
        (o.gun <= takvim.last()? + 5).then(|| takvim.len() - 1)
    }
}

pub struct Siyasi {
    pub epu_z: Vec<f64>,
    pub epu_degisim: f64,
    pub baski: Vec<f64>,
    pub yogunluk: f64,
    pub tur: [f64; 6],
}
pub fn siyasi(takvim: &[Gun], epu: &[(Gun, f64)], ol: &[Olay]) -> Siyasi {
    let n = takvim.len();
    // EPU her gün (hafta sonu dahil) yayınlanır: 7 günlük ortalama, bir gün gecikmeli
    let mut birlesik: BTreeMap<Gun, f64> = takvim.iter().map(|g| (*g, f64::NAN)).collect();
    birlesik.extend(epu.iter().copied());
    let (gunler, mut ham): (Vec<Gun>, Vec<f64>) = birlesik.into_iter().unzip();
    for i in 1..ham.len() {
        if ham[i].is_nan() {
            ham[i] = ham[i - 1];
        }
    }
    let ort7: Vec<f64> = (0..ham.len()).map(|i| ist::ort(&ham[..=i], 7, 1)).collect();
    let h = veri::hizala_v(&gunler, &ort7, takvim);
    let e: Vec<f64> = (0..n).map(|i| if i == 0 { f64::NAN } else { h[i - 1] }).collect();
    let epu_z = (0..n).map(|i| (e[i] - ist::ort(&e[..=i], 252, 60)) / ist::std(&e[..=i], 252, 60)).collect();

    let tau = YARI_OMUR / 2f64.ln();
    let (mut baski, mut yogunluk, mut tur) = (vec![0.0; n], 0.0, [0.0; 6]);
    for o in ol {
        let Some(p) = konum(takvim, o) else { continue };
        for (i, b) in baski.iter_mut().enumerate().skip(p) {
            *b += o.yon * (-((i - p) as f64) / tau).exp();
        }
        let d = (-((n - 1 - p) as f64) / tau).exp();
        yogunluk += d;
        tur[o.tur] += d;
    }
    Siyasi { epu_z, epu_degisim: ist::once(&e, 0).ln() - ist::once(&e, 20).ln(), baski, yogunluk, tur }
}
/// Hissenin, şu an gündemde olan olay türlerine geçmişte verdiği ortalama tepki (S&P'ye göre).
pub fn tepki(c: &[f64], spy: &[f64], takvim: &[Gun], ol: &[Olay], tur: &[f64; 6]) -> f64 {
    let (mut top, mut say) = ([0.0; 6], [0.0; 6]);
    for o in ol {
        let Some(p) = konum(takvim, o) else { continue };
        if p < 1 || p + TEPKI_GUN >= takvim.len() {
            continue;
        }
        let (a, b) = (p - 1, p + TEPKI_GUN - 1);
        let r = (c[b] / c[a] - 1.0) - (spy[b] / spy[a] - 1.0);
        if !r.is_nan() {
            top[o.tur] += r;
            say[o.tur] += 1.0;
        }
    }
    (0..6).filter(|&k| say[k] > 0.0).map(|k| top[k] / (say[k] + 2.0) * tur[k]).sum()
}
/// Belirsizlik endeksindeki günlük değişim (standartlaştırılmış, 1 gün gecikmeli).
pub fn epu_fark(takvim: &[Gun], epu: &[(Gun, f64)]) -> Vec<f64> {
    let (g, v): (Vec<Gun>, Vec<f64>) = epu.iter().copied().unzip();
    let mut x = veri::hizala_v(&g, &v, takvim);
    for i in 1..x.len() {
        if x[i].is_nan() {
            x[i] = x[i - 1];
        }
    }
    let d: Vec<f64> = (0..x.len()).map(|i| if i < 2 { f64::NAN } else { x[i - 1].ln() - x[i - 2].ln() }).collect();
    let (m, s) = (ist::ort(&d, d.len(), 1), ist::std(&d, d.len(), 2));
    d.iter().map(|a| (a - m) / s).collect()
}

pub fn epu_guncelle() -> Result<()> {
    let fred = || -> Result<Vec<(Gun, f64)>> {
        let t = ag::metin("https://fred.stlouisfed.org/graph/fredgraph.csv?id=USEPUINDXD", "Mozilla/5.0", 90)?;
        Ok(t.lines().skip(1).filter_map(|l| {
            let (a, b) = l.split_once(',')?;
            Some((veri::gun_oku(a)?, b.trim().parse().ok()?))
        }).collect())
    };
    let yedek = || -> Result<Vec<(Gun, f64)>> {
        let t = ag::metin("https://www.policyuncertainty.com/media/All_Daily_Policy_Data.csv", "Mozilla/5.0", 90)?;
        let mut r = csv::ReaderBuilder::new().flexible(true).from_reader(t.as_bytes());
        let b: Vec<String> = r.headers()?.iter().map(|h| h.trim().to_lowercase()).collect();
        let s = |ad: &str| b.iter().position(|h| h == ad);
        let (Some(y), Some(a), Some(g), Some(d)) = (s("year"), s("month"), s("day"), s("daily_policy_index")) else {
            bail!("biçim değişmiş")
        };
        Ok(r.records().flatten().filter_map(|k| {
            let n = |i: usize| k.get(i)?.trim().parse::<f64>().ok();
            let t = chrono::NaiveDate::from_ymd_opt(n(y)? as i32, n(a)? as u32, n(g)? as u32)?;
            Some((veri::gun(t), n(d)?))
        }).collect())
    };
    for f in [&fred as &dyn Fn() -> Result<Vec<(Gun, f64)>>, &yedek] {
        match f() {
            Ok(mut v) if v.len() > 1000 => {
                v.sort_by_key(|x| x.0);
                return veri::epu_yaz(&veri::yol("epu.parquet"), &v);
            }
            _ => continue,
        }
    }
    yaz("  ! Belirsizlik endeksi güncellenemedi, eldeki eski veri kullanılacak.");
    Ok(())
}

pub const HABER_KELIME: &[(&str, &[&str])] = &[
    ("ticaret", &["tariff", "trade war", "trade deal", "export control", "embargo", "import duty"]),
    ("jeopolitik", &["invasion", "missile", "airstrike", "ceasefire", "troops", "nuclear", "war "]),
    ("para", &["rate hike", "rate cut", "fed raises", "fed cuts", "emergency rate", "fomc"]),
    ("maliye", &["shutdown", "debt ceiling", "stimulus", "tax bill", "spending bill", "downgrade"]),
    ("seçim", &["election", "impeach", "inauguration", "electoral"]),
    ("kriz", &["bank failure", "bankruptcy", "default", "bailout", "contagion", "pandemic"]),
];
/// Bu kelimelerden birini içeren haberlerin oranı (haberler küçük harfli olmalı).
pub fn kelime_pay(h: &[String], kelime: &[&str]) -> f64 {
    h.iter().filter(|b| kelime.iter().any(|k| b.contains(k))).count() as f64 / h.len().max(1) as f64
}
/// Son 24 saatin haberleri: %25'i aynı konudaysa o gün için "olay" yazılır (data/canli_olaylar.csv).
pub fn haber_tara(a: &Alpaca) -> Result<()> {
    let h: Vec<String> = match a.haberler(None, 24, 50) {
        Ok(h) => h.into_iter().map(|(b, o)| format!("{b} {o}").to_lowercase()).collect(),
        Err(e) => {
            yaz(&format!("  haber alınamadı: {e}"));
            return Ok(());
        }
    };
    if h.is_empty() {
        return Ok(());
    }
    let bugun = veri::gun(Utc::now().date_naive());
    let ol = olay_listesi()?;
    for (tur, kelime) in HABER_KELIME {
        let pay = kelime_pay(&h, kelime);
        let yeni = !ol.iter().any(|o| Some(o.tur) == tur_no(tur) && o.gun >= bugun - 5);
        if pay >= 0.25 && yeni {
            yaz(&format!("  ! Haberlerden yeni olay: {tur} (%{:.0})", pay * 100.0));
            let p = veri::yol("canli_olaylar.csv");
            let ilk = !p.exists();
            let mut w = csv::Writer::from_writer(std::fs::OpenOptions::new().create(true).append(true).open(p)?);
            if ilk {
                w.write_record(["date", "event", "category", "direction"])?;
            }
            w.write_record([&veri::tarih(bugun).to_string(), &format!("Haber yoğunluğu: {tur}"), *tur, "0"])?;
            w.flush()?;
        }
    }
    Ok(())
}
const OLUMLU: &[&str] = &[
    "contract", "agreement", "partnership", "partners with", "collaboration", "awarded", "wins ", "acquire",
    "acquisition of", "approval", "approved", "buyback", "repurchase", "raises guidance", "raises outlook",
    "record revenue", "record quarter", "beats", "upgrade", "strategic investment",
];
const OLUMSUZ: &[&str] = &["investigation", "lawsuit", "fraud", "recall", "downgrade", "misses", "cuts guidance",
                           "lowers guidance", "subpoena", "bankruptcy", "delist"];
/// Son 7 günde şirkete özel olumlu haber var mı? Olumsuz haber de varsa sayılmaz.
pub fn olumlu_haber(a: &Alpaca, t: &str) -> Option<String> {
    let h: Vec<String> = a.haberler(Some(t), 24 * 7, 30).ok()?.into_iter().map(|x| x.0).collect();
    let var = |b: &String, l: &[&str]| { let b = b.to_lowercase(); l.iter().any(|k| b.contains(k)) };
    if h.iter().any(|b| var(b, OLUMSUZ)) {
        return None;
    }
    h.into_iter().find(|b| var(b, OLUMLU))
}
