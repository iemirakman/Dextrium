//! Hisse seçimi: trade (model puanı + beta sınırı), uzun vade (trend + kalite), potansiyel (hızlı büyüyen).
use crate::{ayar::*, tablo::{azalan, Tablo}};
use std::collections::{BTreeMap, HashSet};

/// Aynı şirketin iki hisse sınıfı varsa (GOOG + GOOGL) ilkini tutar; satır numaraları döner.
fn tekille(t: &Tablo, ix: &[usize]) -> Vec<usize> {
    let mut var: HashSet<&str> = HashSet::new();
    ix.iter().copied().filter(|&i| {
        let h = t.hisse[i].as_str();
        let g = AYNI_SIRKET.iter().find(|g| g.contains(&h));
        let yeni = !var.contains(h);
        match g {
            Some(g) => var.extend(g.iter()),
            None => { var.insert(h); }
        }
        yeni
    }).collect()
}
fn beta(t: &Tablo, i: usize) -> f64 {
    let b = t.d("beta_120", i);
    if b.is_nan() { 1.0 } else { b }
}
pub fn ort_beta(t: &Tablo) -> f64 {
    (0..t.len()).map(|i| beta(t, i)).sum::<f64>() / t.len().max(1) as f64
}
/// En yüksek puanlı 20 hisse. Ortalama beta sınırı aşarsa en sert hisse, sıradaki en iyi sakin hisseyle değişir.
pub fn trade(t: &Tablo) -> Tablo {
    let t = t.suz(|i| t.d("dollar_vol", i).exp_m1() >= TRADE_MIN_HACIM && t.d("close", i) >= MIN_FIYAT);
    let puan: Vec<f64> = (0..t.len()).map(|i| t.d("score", i) + YONETICI_BONUS * t.d("ins_cluster", i)
        + YONETICI_BONUS / 3.0 * t.d("ins_buyers", i).min(3.0)).collect();
    let mut sira = tekille(&t, &azalan(&puan));
    let mut havuz = sira.split_off(TRADE_N.min(sira.len()));
    for _ in 0..TRADE_N * 3 {
        if sira.is_empty() || sira.iter().map(|&i| beta(&t, i)).sum::<f64>() / sira.len() as f64 <= TRADE_MAX_BETA {
            break;
        }
        let Some(j) = havuz.iter().position(|&i| beta(&t, i) < TRADE_MAX_BETA) else { break };
        let sert = (0..sira.len()).fold(0, |a, k| if beta(&t, sira[k]) > beta(&t, sira[a]) { k } else { a });
        sira.remove(sert);
        sira.push(havuz.remove(j));
    }
    t.sec(&sira)
}
/// Eşit ağırlık: hisse → trade cebindeki payı.
pub fn paylar(t: &Tablo) -> BTreeMap<String, f64> {
    let w = (1.0 / t.len().max(1) as f64).min(MAX_POZISYON / TRADE_PAY);
    t.hisse.iter().map(|h| (h.clone(), w)).collect()
}
fn en_iyi(t: &Tablo, puan: &[f64], n: usize) -> Vec<String> {
    let ix: Vec<usize> = azalan(puan).into_iter().take(n * 2).collect();
    tekille(t, &ix).into_iter().take(n).map(|i| t.hisse[i].clone()).collect()
}
fn topla(t: &Tablo, m: &[(f64, &str, bool)]) -> Vec<f64> {
    let mut p: Vec<f64> = t.al("ins_cluster").iter().map(|a| 0.5 * a).collect();
    for (k, ad, artan) in m {
        p.iter_mut().zip(t.puan(ad, *artan)).for_each(|(a, b)| *a += k * b);
    }
    p
}
fn tam(t: &Tablo, i: usize, ad: &[&str]) -> bool {
    ad.iter().all(|a| !t.d(a, i).is_nan())
}
/// Trend + Buffett tarzı kalite, güvenli ve ucuz.
pub fn uzun(t: &Tablo, n: usize) -> Vec<String> {
    let d = |a, i| t.d(a, i);
    let t = t.suz(|i| tam(t, i, &["mom_12_1", "mom_6", "vol_60", "dv", "px_sma200", "sma50_200"])
        && d("close", i) >= MIN_FIYAT && d("dv", i) >= UZUN_MIN_HACIM && d("px_sma200", i) > 0.0 && d("sma50_200", i) > 0.0
        && d("dd_1y", i) > -0.35
        && !(d("profitable", i) == 0.0 || d("debt_equity", i) > 4.0 || d("rev_growth", i) < 0.0));
    let p = topla(&t, &[
        (1.0, "mom_12_1", true), (0.5, "mom_6", true), (0.6, "dv", true),
        (0.5, "roe", true), (0.3, "net_margin", true), (0.4, "fscore", true), (0.3, "debt_equity", false),
        (0.4, "beta", false), (0.2, "vol_60", false),
        (0.4, "earn_yield", true), (0.2, "book_yield", true), (0.3, "rev_growth", true),
    ]);
    en_iyi(&t, &p, n)
}
/// Satışı hızla büyüyen, kârlılığa giden, trendi yukarı küçük/orta şirketler.
pub fn potansiyel(t: &Tablo, n: usize) -> Vec<String> {
    let d = |a, i| t.d(a, i);
    let sifir = |x: f64, y: f64| if x.is_nan() { y } else { x };
    let t = t.suz(|i| tam(t, i, &["log_mcap", "rev_growth", "px_sma200", "sma50_200", "mom_6", "dv", "close"])
        && d("log_mcap", i) >= POT_MIN_DEGER.ln() && d("log_mcap", i) <= POT_MAX_DEGER.ln()
        && d("rev_growth", i) >= POT_MIN_BUYUME && d("px_sma200", i) > 0.0 && d("sma50_200", i) > 0.0 && d("mom_6", i) > 0.0
        && d("dd_1y", i) > -0.40 && d("close", i) >= MIN_FIYAT && d("dv", i) >= TRADE_MIN_HACIM
        && d("rev_growth", i) >= sifir(d("rev_growth_3m_ago", i), -1.0) * 0.9
        && (d("profitable", i) == 1.0 || d("ni_growth", i) > 0.0) && sifir(d("ocf_yield", i), 0.0) > -0.10);
    let p = topla(&t, &[(1.0, "rev_growth", true), (0.8, "mom_12_1", true), (0.4, "mom_6", true), (0.4, "fscore", true)]);
    en_iyi(&t, &p, n)
}
