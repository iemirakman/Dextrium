"""Rust ile Python botunun aynı veride aynı sonucu verip vermediğini kontrol eder.
Önce:  borsa-botu sinyal --kontrol
Sonra: python araclar/karsilastir.py "C:\\...\\abd-borsa-botu"      (Rust klasörünün içinden)
Python botunun dosyalarına yazmaz, hesaba bağlanmaz.
"""
import json
import sys
import warnings
from pathlib import Path

import numpy as np
import pandas as pd

sys.dont_write_bytecode = True
warnings.filterwarnings("ignore")
rust = Path.cwd()
sys.path.insert(0, sys.argv[1])
import config  # noqa: E402

config.DATA_DIR, config.MODEL_DIR = rust / "data", rust / "models"
from bot import data, dip, features, growth, model  # noqa: E402

piyasa, fiyat = data.load_market(), data.load_prices()
t = features.build(fiyat, piyasa, keep_dates="last").dropna(subset=["ret_120"]).copy()
ozellik = model.model_features()
t["score"] = model.load().predict(t[ozellik])
t = t.sort_values("score", ascending=False)
p = data.load_all_prices()
uzun = features.build_long(p[p["date"] >= p["date"].max() - pd.Timedelta(days=420)], piyasa, keep_dates="last")
d = dip.build(p, piyasa)
d = d[d["date"] == d["date"].max()] if len(d) else d
py = {"gun": str(t["date"].max().date()), "trade": model.select_picks(t)["ticker"].tolist(),
      "uzun": model.long_picks(uzun), "potansiyel": growth.picks(uzun),
      "dusus": dip.candidates(d, rules=config.DIP_RULES)["ticker"].tolist() if len(d) else []}
rs = json.loads((rust / "raporlar/kontrol_secimler.json").read_text(encoding="utf-8"))
g = pd.read_csv(rust / "raporlar/kontrol_gostergeler.csv", keep_default_na=False, na_values=["NaN"]).set_index("ticker")
g = g.apply(pd.to_numeric)
t = t.set_index("ticker")

sorun = set(g.index) != set(t.index)
print(f"Hisse sayısı: Python {len(t)}, Rust {len(g)}")
g = g.reindex(t.index)
for c in ozellik + ["score"]:
    a, b = t[c].astype(float), g[c].replace([np.inf, -np.inf], np.nan)
    fark = (a - b).abs() / a.abs().clip(lower=1e-3)
    kotu = int((fark > 1e-3).sum() + (a.isna() != b.isna()).sum())
    if kotu:
        sorun = True
        print(f"  FARK {c}: {kotu} hisse, en büyük oran {fark.max():.4g}")
print(f"Puan farkı en fazla {(t['score'] - g['score']).abs().max():.2e}")
for k in py:
    # eşit paylı ceplerde sıra önemsiz; düşüş cebinde ilk sıradakiler önce alınır
    ayni = sorted(py[k]) == sorted(rs[k]) if k in ("trade", "uzun", "potansiyel") else py[k] == rs[k]
    sorun |= not ayni
    print(f"{k:<11} {'AYNI' if ayni else 'FARKLI'} ({len(py[k]) if isinstance(py[k], list) else py[k]})")
    if not ayni:
        print("   Python:", py[k], "\n   Rust  :", rs[k])
print("SONUÇ:", "FARK VAR" if sorun else "iki bot aynı")
sys.exit(int(sorun))
