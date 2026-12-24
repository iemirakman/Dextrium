//! Bir günün tüm hisseleri: satır = hisse, sütun = gösterge.
use crate::ist;
use std::collections::HashMap;

#[derive(Default, Clone)]
pub struct Tablo {
    pub gun: i32,
    pub hisse: Vec<String>,
    s: HashMap<String, Vec<f64>>,
}
impl Tablo {
    pub fn yeni(gun: i32, hisse: Vec<String>) -> Self {
        Tablo { gun, hisse, s: HashMap::new() }
    }
    pub fn len(&self) -> usize {
        self.hisse.len()
    }
    pub fn koy(&mut self, ad: &str, v: Vec<f64>) {
        assert_eq!(v.len(), self.len());
        self.s.insert(ad.into(), v);
    }
    /// Python tarafı göstergeleri 32 bit saklıyor; aynı sonucu almak için aynı yuvarlama.
    pub fn koy32(&mut self, ad: &str, v: Vec<f64>) {
        self.koy(ad, v.into_iter().map(|a| a as f32 as f64).collect());
    }
    pub fn var_mi(&self, ad: &str) -> bool {
        self.s.contains_key(ad)
    }
    pub fn al(&self, ad: &str) -> &[f64] {
        self.s.get(ad).unwrap_or_else(|| panic!("{ad} göstergesi yok"))
    }
    pub fn d(&self, ad: &str, i: usize) -> f64 {
        self.al(ad)[i]
    }
    pub fn bul(&self, t: &str) -> Option<usize> {
        self.hisse.iter().position(|h| h == t)
    }
    pub fn sec(&self, ix: &[usize]) -> Tablo {
        Tablo {
            gun: self.gun,
            hisse: ix.iter().map(|&i| self.hisse[i].clone()).collect(),
            s: self.s.iter().map(|(k, v)| (k.clone(), ix.iter().map(|&i| v[i]).collect())).collect(),
        }
    }
    pub fn suz(&self, f: impl Fn(usize) -> bool) -> Tablo {
        self.sec(&(0..self.len()).filter(|&i| f(i)).collect::<Vec<_>>())
    }
    pub fn sira(&self, ad: &str, artan: bool) -> Vec<f64> {
        ist::sira(self.al(ad), artan)
    }
    /// Sıra puanı; verisi olmayan hisse ortada (0,5) sayılır.
    pub fn puan(&self, ad: &str, artan: bool) -> Vec<f64> {
        self.sira(ad, artan).into_iter().map(|a| if a.is_nan() { 0.5 } else { a }).collect()
    }
}
/// Büyükten küçüğe sıra numaraları (eşitlikte ilk gelen önde).
pub fn azalan(x: &[f64]) -> Vec<usize> {
    let mut ix: Vec<usize> = (0..x.len()).collect();
    ix.sort_by(|&a, &b| x[b].total_cmp(&x[a]));
    ix
}
