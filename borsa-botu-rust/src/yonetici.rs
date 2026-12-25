//! Yönetici alımları: geçmiş tablo (Python 'kur' hazırlar) + adayların son 30 günlük canlı Form 4 bildirimleri.
use crate::{ag, ayar, tablo::Tablo, veri::{self, Gun}, yaz};
use anyhow::Result;
use arrow_array::{cast::AsArray, Array};
use arrow_schema::DataType::*;
use chrono::Datelike;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::time::{Duration, Instant};

const PENCERE: i32 = 30;
#[derive(Clone)]
struct Alim {
    kisi: String,
    gun: Gun,
    ay: i32,
    rutin: bool,
}
#[derive(Default, Clone)]
pub struct Yonetici(HashMap<String, Vec<Alim>>);

fn ay(g: Gun) -> i32 {
    let d = veri::tarih(g);
    d.year() * 12 + d.month0() as i32
}
impl Yonetici {
    pub fn oku() -> Result<Yonetici> {
        let mut m: HashMap<String, Vec<Alim>> = HashMap::new();
        let p = veri::yol("yonetici_alimlari.parquet");
        if p.exists() {
            let c = [("ticker", LargeUtf8), ("owner", LargeUtf8), ("filed", Date32), ("trans", Date32), ("routine", Boolean)];
            veri::parquet_oku(&p, &c, |k| {
                for i in 0..k[0].len() {
                    if k[0].is_null(i) {
                        continue;
                    }
                    let Some(g) = veri::gunu(&k[2], i) else { continue };
                    m.entry(veri::yazi(&k[0], i).into()).or_default().push(Alim {
                        kisi: veri::yazi(&k[1], i).into(), gun: g, ay: ay(veri::gunu(&k[3], i).unwrap_or(g)),
                        rutin: k[4].as_boolean().value(i),
                    });
                }
            })?;
        }
        Ok(Yonetici(m))
    }
    /// Son 30 günde kendi şirketinin hissesini alan yönetici sayısı (her yıl aynı ay yapılan rutin alımlar hariç).
    pub fn ekle(&self, t: &mut Tablo) {
        let v: Vec<f64> = t.hisse.iter().map(|h| {
            let mut gunluk: BTreeMap<Gun, HashSet<&str>> = BTreeMap::new();
            for a in self.0.get(h).into_iter().flatten() {
                if !a.rutin && a.gun + 1 <= t.gun && a.gun + 1 > t.gun - PENCERE {
                    gunluk.entry(a.gun).or_default().insert(&a.kisi);
                }
            }
            gunluk.values().map(|s| s.len()).sum::<usize>() as f64
        }).collect();
        t.koy("ins_cluster", v.iter().map(|&a| (a >= 2.0) as u8 as f64).collect());
        t.koy("ins_buyers", v);
    }
    /// Adayların son bildirimlerini SEC'ten okuyup ekler. SEC yavaşsa 2 dakikada bırakır.
    pub fn canli(&self, hisseler: &[String]) -> Yonetici {
        let mut y = self.clone();
        let Ok(cik) = std::fs::read_to_string(veri::yol("sec_cik.json")).map_err(anyhow::Error::from)
            .and_then(|s| Ok(serde_json::from_str::<HashMap<String, u64>>(&s)?)) else {
            yaz("  sec_cik.json yok: canlı yönetici alımı atlandı");
            return y;
        };
        let t0 = Instant::now();
        let mut yeni: Vec<(String, Alim)> = vec![];
        for (i, h) in hisseler.iter().enumerate() {
            if t0.elapsed().as_secs() > ayar::CANLI_YONETICI_SN {
                yaz(&format!("  (canlı yönetici alımı: süre doldu, {i}/{} hisse bakıldı)", hisseler.len()));
                break;
            }
            if let Some(c) = cik.get(h) {
                // tek hissede hata olursa o hisse çeyreklik veriyle değerlendirilir
                let _ = sirket(*c, t0, |kisi, gun, trans| {
                    yeni.push((h.clone(), Alim { kisi, gun, ay: ay(trans.unwrap_or(gun)), rutin: false }))
                });
            }
        }
        let kisiler: HashSet<&str> = yeni.iter().map(|a| a.1.kisi.as_str()).collect();
        let gecmis: HashSet<(String, i32)> = self.0.values().flatten().chain(yeni.iter().map(|a| &a.1))
            .filter(|a| kisiler.contains(a.kisi.as_str())).map(|a| (a.kisi.clone(), a.ay)).collect();
        for (h, mut a) in yeni {
            a.rutin = (1..=3).all(|k| gecmis.contains(&(a.kisi.clone(), a.ay - 12 * k)));
            let v = y.0.entry(h).or_default();
            if !v.iter().any(|x| x.kisi == a.kisi && x.gun == a.gun) {
                v.push(a);
            }
        }
        y
    }
}
fn sirket(cik: u64, t0: Instant, mut f: impl FnMut(String, Gun, Option<Gun>)) -> Result<()> {
    let ua = format!("borsa-botu kisisel-arastirma {}", std::env::var("SEC_EMAIL").unwrap_or_default());
    let mola = || std::thread::sleep(Duration::from_millis(120)); // SEC sınırı: saniyede 10 istek
    let v: serde_json::Value = serde_json::from_str(&ag::metin(&format!("https://data.sec.gov/submissions/CIK{cik:010}.json"), &ua, 20)?)?;
    mola();
    let r = &v["filings"]["recent"];
    let bas = veri::gun(chrono::Local::now().date_naive()) - PENCERE - 2;
    let mut n = 0;
    for i in 0..r["form"].as_array().map_or(0, |a| a.len()) {
        let y = |k: &str| r[k][i].as_str().unwrap_or("");
        let Some(g) = veri::gun_oku(y("filingDate")) else { continue };
        if !matches!(y("form"), "4" | "4/A") || g < bas {
            continue;
        }
        n += 1;
        if n > ayar::CANLI_YONETICI_BILDIRIM || t0.elapsed().as_secs() > ayar::CANLI_YONETICI_SN {
            break;
        }
        let u = format!("https://www.sec.gov/Archives/edgar/data/{cik}/{}/{}", y("accessionNumber").replace('-', ""),
                        y("primaryDocument").rsplit('/').next().unwrap_or(""));
        let x = ag::metin(&u, &ua, 15);
        mola();
        if let Some((kisi, islemler)) = x.ok().and_then(|x| form4(&x)) {
            for t in islemler {
                f(kisi.clone(), g, t);
            }
        }
    }
    Ok(())
}
/// Form 4: yöneticinin açık piyasadan yaptığı alımlar (kod "P"). Önceden planlanmış (10b5-1) işlemler sayılmaz.
fn form4(x: &str) -> Option<(String, Vec<Option<Gun>>)> {
    let d = roxmltree::Document::parse(x).ok()?;
    let bul = |n: roxmltree::Node, ad: &str| n.descendants().find(|a| a.has_tag_name(ad))
        .map(|a| a.descendants().filter_map(|b| b.is_text().then(|| b.text().unwrap_or(""))).collect::<String>().trim().to_string());
    let k = d.root();
    let evet = |ad: &str| matches!(bul(k, ad).as_deref(), Some("1" | "true"));
    if evet("aff10b5One") || !(evet("isDirector") || evet("isOfficer")) {
        return None;
    }
    let v = k.descendants().filter(|n| n.has_tag_name("nonDerivativeTransaction"))
        .filter(|n| bul(*n, "transactionCode").as_deref() == Some("P"))
        .map(|n| bul(n, "transactionDate").and_then(|s| veri::gun_oku(&s))).collect();
    Some((bul(k, "rptOwnerCik").unwrap_or_default(), v))
}
#[cfg(test)]
mod testler {
    #[test]
    fn form4_sadece_alim() {
        let x = |kod: &str, plan: &str| format!("<ownershipDocument><aff10b5One>{plan}</aff10b5One><reportingOwner><reportingOwnerId>\
            <rptOwnerCik>77</rptOwnerCik></reportingOwnerId><reportingOwnerRelationship><isDirector>1</isDirector></reportingOwnerRelationship>\
            </reportingOwner><nonDerivativeTransaction><transactionDate><value>2026-12-01</value></transactionDate>\
            <transactionCoding><transactionCode>{kod}</transactionCode></transactionCoding></nonDerivativeTransaction></ownershipDocument>");
        assert_eq!(super::form4(&x("P", "0")).unwrap().1.len(), 1);
        assert_eq!(super::form4(&x("S", "0")).unwrap().1.len(), 0);
        assert!(super::form4(&x("P", "1")).is_none());
    }
}
