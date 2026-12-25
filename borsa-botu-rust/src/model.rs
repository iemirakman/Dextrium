//! Python'da eğitilen LightGBM modelini (models/model.txt) okur ve puan hesaplar.
use crate::tablo::Tablo;
use anyhow::{bail, Context, Result};
use std::{collections::HashMap, str::FromStr};

struct Agac {
    ozellik: Vec<usize>,
    esik: Vec<f64>,
    karar: Vec<u8>,
    sol: Vec<i32>,
    sag: Vec<i32>,
    yaprak: Vec<f64>,
    kat_sinir: Vec<usize>,
    kat_esik: Vec<u32>,
}
pub struct Model {
    pub ozellikler: Vec<String>,
    agaclar: Vec<Agac>,
}
fn liste<T: FromStr>(m: &HashMap<&str, &str>, k: &str) -> Result<Vec<T>> {
    m.get(k).unwrap_or(&"").split_whitespace()
        .map(|a| a.parse::<T>().map_err(|_| anyhow::anyhow!("model.txt: {k} okunamadı: {a}"))).collect()
}
impl Agac {
    fn deger(&self, x: &[f64]) -> f64 {
        if self.ozellik.is_empty() {
            return self.yaprak[0];
        }
        let mut n = 0i32;
        while n >= 0 {
            let i = n as usize;
            let (k, mut v) = (self.karar[i], x[self.ozellik[i]]);
            let sola = if k & 1 == 1 {
                // sektör gibi kategori sütunu
                !v.is_nan() && v >= 0.0 && {
                    let (c, j) = (v as usize, self.esik[i] as usize);
                    let bit = &self.kat_esik[self.kat_sinir[j]..self.kat_sinir[j + 1]];
                    c / 32 < bit.len() && bit[c / 32] >> (c % 32) & 1 == 1
                }
            } else {
                let eksik = (k >> 2) & 3; // 0: yok, 1: sıfır eksik sayılır, 2: NaN eksik sayılır
                if v.is_nan() && eksik != 2 {
                    v = 0.0;
                }
                if (eksik == 1 && v.abs() <= 1e-35) || (eksik == 2 && v.is_nan()) { k & 2 != 0 } else { v <= self.esik[i] }
            };
            n = if sola { self.sol[i] } else { self.sag[i] };
        }
        self.yaprak[!n as usize]
    }
}
impl Model {
    pub fn oku(yol: &str) -> Result<Model> {
        Self::coz(&std::fs::read_to_string(yol).with_context(|| format!("{yol} yok; önce 'veri-al' çalıştır"))?)
    }
    fn coz(s: &str) -> Result<Model> {
        let mut parca = s.split("\nTree=");
        let bas = parca.next().unwrap_or("");
        let ozellikler: Vec<String> = bas.lines().find_map(|l| l.strip_prefix("feature_names="))
            .context("model.txt: feature_names yok")?.split_whitespace().map(String::from).collect();
        if !bas.contains("objective=binary sigmoid:1") {
            bail!("model.txt: beklenmeyen model türü");
        }
        let mut agaclar = vec![];
        for p in parca {
            let m: HashMap<&str, &str> = p.split("end of trees").next().unwrap().lines().filter_map(|l| l.split_once('=')).collect();
            if m.get("is_linear").is_some_and(|v| *v != "0") {
                bail!("model.txt: doğrusal ağaç desteklenmiyor");
            }
            let a = Agac {
                ozellik: liste(&m, "split_feature")?, esik: liste(&m, "threshold")?, karar: liste(&m, "decision_type")?,
                sol: liste(&m, "left_child")?, sag: liste(&m, "right_child")?, yaprak: liste(&m, "leaf_value")?,
                kat_sinir: liste(&m, "cat_boundaries")?, kat_esik: liste(&m, "cat_threshold")?,
            };
            let n = a.ozellik.len();
            if a.yaprak.len() != n + 1 || [a.esik.len(), a.karar.len(), a.sol.len(), a.sag.len()] != [n; 4] {
                bail!("model.txt eksik ya da bozuk");
            }
            agaclar.push(a);
        }
        if agaclar.is_empty() {
            bail!("model.txt içinde ağaç yok");
        }
        Ok(Model { ozellikler, agaclar })
    }
    pub fn puanla(&self, t: &Tablo) -> Result<Vec<f64>> {
        if let Some(e) = self.ozellikler.iter().find(|o| !t.var_mi(o)) {
            bail!("Model '{e}' göstergesini istiyor ama Rust botu bunu hesaplamıyor");
        }
        let s: Vec<&[f64]> = self.ozellikler.iter().map(|o| t.al(o)).collect();
        Ok((0..t.len()).map(|i| {
            let x: Vec<f64> = s.iter().map(|c| {
                let v = c[i] as f32 as f64;
                if v.is_finite() { v } else { f64::NAN }
            }).collect();
            1.0 / (1.0 + (-self.agaclar.iter().map(|a| a.deger(&x)).sum::<f64>()).exp())
        }).collect())
    }
}
