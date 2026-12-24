//! Temel göstergeler: o gün BİLİNEN bilanço rakamları (tabloyu Python 'kur' hazırlar).
use crate::{tablo::Tablo, veri::{self, Gun}};
use anyhow::Result;
use arrow_schema::DataType::*;
use std::collections::HashMap;

#[derive(Clone, Copy)]
struct Satir {
    gun: Gun,
    v: [f64; 9],
}
const AD: [&str; 9] = ["rev", "rev_prev", "ni", "ni_prev", "ocf", "equity", "liab", "assets", "shares"];
const BOS: [f64; 9] = [f64::NAN; 9];
#[derive(Default)]
pub struct Temel(HashMap<String, Vec<Satir>>);

impl Temel {
    pub fn oku() -> Result<Temel> {
        let mut m: HashMap<String, Vec<Satir>> = HashMap::new();
        let p = veri::yol("temel_gostergeler.parquet");
        if !p.exists() {
            crate::yaz("  ! temel_gostergeler.parquet yok: bilanço verisi olmadan devam ediliyor");
            return Ok(Temel(m));
        }
        let mut c = vec![("avail", Date32), ("ticker", LargeUtf8)];
        c.extend(AD.iter().map(|a| (*a, Float64)));
        veri::parquet_oku(&p, &c, |k| {
            for i in 0..k[0].len() {
                if let Some(g) = veri::gunu(&k[0], i) {
                    let v = std::array::from_fn(|j| veri::sayi(&k[j + 2], i));
                    m.entry(veri::yazi(&k[1], i).to_string()).or_default().push(Satir { gun: g, v });
                }
            }
        })?;
        m.values_mut().for_each(|v| v.sort_by_key(|s| s.gun));
        Ok(Temel(m))
    }
    /// g gününde bilinen son bilanço.
    fn bilinen(&self, t: &str, g: Gun) -> Option<Satir> {
        let v = self.0.get(t)?;
        let i = v.partition_point(|s| s.gun <= g);
        (i > 0).then(|| v[i - 1])
    }
    pub fn satis_buyume(&self, t: &str, g: Gun) -> f64 {
        let v = self.bilinen(t, g).map_or(BOS, |s| s.v);
        kis(v[0] / poz(v[1]) - 1.0, -1.0, 5.0)
    }
    pub fn ekle(&self, t: &mut Tablo) {
        const C: [&str; 13] = ["log_mcap", "earn_yield", "sales_yield", "book_yield", "ocf_yield", "net_margin", "roe",
                               "debt_equity", "rev_growth", "ni_growth", "days_since_report", "profitable", "fscore"];
        let mut out = vec![vec![f64::NAN; t.len()]; C.len()];
        for i in 0..t.len() {
            let s = self.bilinen(&t.hisse[i], t.gun);
            let [rev, rev0, ni, ni0, ocf, oz, borc, varlik, adet] = s.map_or(BOS, |s| s.v);
            let [r1, _, n1, _, _, _, b1, v1, a1] = self.bilinen(&t.hisse[i], t.gun - 365).map_or(BOS, |s| s.v);
            let deger = t.d("close", i) * adet;
            let verim = |x: f64| { let y = x / deger; if y.is_finite() { kis(y, -1.0, 5.0) } else { f64::NAN } };
            // Piotroski F-Skoru: iyileşen / sağlam olan maddelerin oranı
            let k = |a: f64, b: f64, dogru: bool| (!a.is_nan() && !b.is_nan()).then_some(dogru);
            let (roa, roa0) = (ni / poz(varlik), n1 / poz(v1));
            let (kal, kal0) = (borc / poz(varlik), b1 / poz(v1));
            let (hiz, hiz0) = (rev / poz(varlik), r1 / poz(v1));
            let (mar, mar0) = (ni / poz(rev), n1 / poz(r1));
            let m: Vec<bool> = [k(roa, 0.0, roa > 0.0), k(ocf, 0.0, ocf > 0.0), k(roa, roa0, roa > roa0), k(ocf, ni, ocf > ni),
                                k(kal, kal0, kal < kal0), k(adet, a1, adet <= a1 * 1.02), k(hiz, hiz0, hiz > hiz0),
                                k(mar, mar0, mar > mar0)].into_iter().flatten().collect();
            let f = if m.len() >= 4 { m.iter().filter(|x| **x).count() as f64 / m.len() as f64 } else { f64::NAN };
            let v = [poz(deger).ln(), verim(ni), verim(rev), verim(oz), verim(ocf), kis(ni / poz(rev), -2.0, 1.0),
                     kis(ni / poz(oz), -2.0, 2.0), kis(borc / poz(oz), 0.0, 20.0), kis(rev / poz(rev0) - 1.0, -1.0, 5.0),
                     kis((ni - ni0) / ni0.abs(), -5.0, 5.0), s.map_or(f64::NAN, |s| ((t.gun - s.gun) as f64).min(400.0)),
                     if ni.is_nan() { ni } else { (ni > 0.0) as u8 as f64 }, f];
            v.into_iter().enumerate().for_each(|(j, a)| out[j][i] = a);
        }
        C.iter().zip(out).for_each(|(c, v)| t.koy(c, v));
    }
}
fn poz(x: f64) -> f64 {
    if x > 0.0 { x } else { f64::NAN }
}
fn kis(x: f64, a: f64, b: f64) -> f64 {
    if x.is_nan() { x } else { x.clamp(a, b) }
}
