use crate::sources::Sources;
use serde_json::{Value, json};

pub const INSURANCE: &[(&str, &str, i64, i64)] = &[
    ("bhxh", "3383", 1750, 800),
    ("bhyt", "3384", 300, 150),
    ("bhtn", "3386", 100, 100),
    ("kpcd", "3382", 200, 0),
];

fn pct(base: i64, bp: i64) -> i64 {
    let x = base as i128 * bp as i128;
    let r = if x >= 0 {
        (x + 5000) / 10000
    } else {
        (x - 5000) / 10000
    };
    r as i64
}

fn strs(v: &Value) -> Vec<String> {
    v.as_array()
        .map(|a| {
            a.iter()
                .filter_map(|x| x.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default()
}

pub fn doi_chieu_tong(input: &Value, src: &mut Sources) -> Result<Value, String> {
    let refs = strs(&input["cac_nguon"]);
    if refs.is_empty() {
        return Err("Cần ít nhất một nguồn trong cac_nguon.".into());
    }
    let mut sum: i64 = 0;
    for r in &refs {
        sum = sum.checked_add(src.get(r)?).ok_or("Tổng tràn số.")?;
    }
    let k = src.next_calc();
    src.put(&format!("{k}.tong"), None, sum);
    let mut out = json!({ "ket_qua": k, "tong": sum, "so_nguon": refs.len(), "nguon_tong": format!("{k}.tong") });
    if let Some(t) = input["tong_nguon"].as_str().filter(|s| !s.is_empty()) {
        let file_total = src.get(t)?;
        out["tong_tep"] = json!(file_total);
        out["khop"] = json!(file_total == sum);
        out["chenh_lech"] = json!(sum - file_total);
    }
    Ok(out)
}

pub fn tinh_tong(input: &Value, src: &mut Sources) -> Result<Value, String> {
    let cong = strs(&input["cong"]);
    let tru = strs(&input["tru"]);
    if cong.is_empty() {
        return Err("Cần ít nhất một nguồn trong cong.".into());
    }
    let mut v: i64 = 0;
    for r in &cong {
        v = v.checked_add(src.get(r)?).ok_or("Tổng tràn số.")?;
    }
    for r in &tru {
        v = v.checked_sub(src.get(r)?).ok_or("Tổng tràn số.")?;
    }
    let k = src.next_calc();
    src.put(&format!("{k}.ket_qua"), None, v);
    Ok(json!({ "ket_qua": v, "nguon": format!("{k}.ket_qua") }))
}

pub fn tinh_trich_theo_luong(input: &Value, src: &mut Sources) -> Result<Value, String> {
    let groups = input["nhom"].as_array().cloned().unwrap_or_default();
    if groups.is_empty() {
        return Err("Cần ít nhất một nhóm (ma, tk_chi_phi, luong_nguon).".into());
    }
    let k = src.next_calc();
    let mut total_dn = vec![0i64; INSURANCE.len()];
    let mut total_nld = vec![0i64; INSURANCE.len()];
    let mut out = Vec::new();
    for g in &groups {
        let ma = g["ma"].as_str().unwrap_or("").trim().to_owned();
        if ma.is_empty() || ma.contains(['.', ' ']) {
            return Err("Mã nhóm phải có và không chứa dấu chấm, khoảng trắng.".into());
        }
        let base = src.get(g["luong_nguon"].as_str().unwrap_or(""))?;
        let mut dn = serde_json::Map::new();
        let mut nld = serde_json::Map::new();
        for (i, (key, acct, edn, enld)) in INSURANCE.iter().enumerate() {
            let a = pct(base, *edn);
            let b = pct(base, *enld);
            total_dn[i] += a;
            total_nld[i] += b;
            src.put(&format!("{k}.{ma}.dn_{key}"), None, a);
            dn.insert(
                format!("{key} ({acct})"),
                json!({ "so_tien": a, "nguon": format!("{k}.{ma}.dn_{key}") }),
            );
            if *enld > 0 {
                src.put(&format!("{k}.{ma}.nld_{key}"), None, b);
                nld.insert(
                    format!("{key} ({acct})"),
                    json!({ "so_tien": b, "nguon": format!("{k}.{ma}.nld_{key}") }),
                );
            }
        }
        out.push(
            json!({ "ma": ma, "tk_chi_phi": g["tk_chi_phi"], "luong_dong_bao_hiem": base,
            "doanh_nghiep_chiu": dn, "nguoi_lao_dong_chiu": nld }),
        );
    }
    let mut tong = serde_json::Map::new();
    for (i, (key, _, _, enld)) in INSURANCE.iter().enumerate() {
        src.put(&format!("{k}.tong.dn_{key}"), None, total_dn[i]);
        tong.insert(format!("dn_{key}"), json!(total_dn[i]));
        if *enld > 0 {
            src.put(&format!("{k}.tong.nld_{key}"), None, total_nld[i]);
            tong.insert(format!("nld_{key}"), json!(total_nld[i]));
        }
    }
    Ok(json!({ "ket_qua": k,
        "ty_le": "DN: BHXH 17,5%, BHYT 3%, BHTN 1%, KPCĐ 2%; NLĐ: BHXH 8%, BHYT 1,5%, BHTN 1%",
        "cac_nhom": out, "tong": tong }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn insurance_and_totals() {
        let mut s = Sources::default();
        s.put("T1:Luong!H10", Some("Luong!H10"), 10_000_000);
        s.put("T1:Luong!H11", Some("Luong!H11"), 20_000_003);
        let r = tinh_trich_theo_luong(
            &json!({"nhom":[{"ma":"VP","tk_chi_phi":"6421","luong_nguon":"Luong!H10"},{"ma":"SX","tk_chi_phi":"622","luong_nguon":"Luong!H11"}]}),
            &mut s,
        )
        .unwrap();
        assert_eq!(r["ket_qua"], "KQ1");
        assert_eq!(s.get("KQ1.VP.dn_bhxh"), Ok(1_750_000));
        assert_eq!(s.get("KQ1.VP.nld_bhxh"), Ok(800_000));
        assert_eq!(s.get("KQ1.SX.dn_bhyt"), Ok(600_000));
        assert_eq!(s.get("KQ1.tong.dn_kpcd"), Ok(600_000));
        assert!(s.get("KQ1.VP.nld_kpcd").is_err());
        let d = doi_chieu_tong(
            &json!({"cac_nguon":["Luong!H10","Luong!H11"],"tong_nguon":"Luong!H10"}),
            &mut s,
        )
        .unwrap();
        assert_eq!(d["tong"], 30_000_003);
        assert_eq!(d["khop"], false);
        assert_eq!(s.get("KQ2.tong"), Ok(30_000_003));
        let t = tinh_tong(&json!({"cong":["KQ2.tong"],"tru":["Luong!H10"]}), &mut s).unwrap();
        assert_eq!(t["ket_qua"], 20_000_003);
        assert!(doi_chieu_tong(&json!({"cac_nguon":["X!A1"]}), &mut s).is_err());
    }
}
