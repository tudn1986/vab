use crate::common::Api;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::PathBuf;
use time::Date;
use vab_app::input::OpeningLineInput;
use vab_testkit::*;

fn golden_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/golden/A")
}

fn read_rows(rel: &str) -> Vec<HashMap<String, String>> {
    let text = std::fs::read_to_string(golden_dir().join(rel)).expect("golden file");
    let mut it = text.lines().filter(|l| !l.trim().is_empty());
    let head: Vec<String> = it
        .next()
        .expect("header")
        .trim_start_matches('\u{feff}')
        .split(',')
        .map(str::to_owned)
        .collect();
    it.map(|l| {
        head.iter()
            .cloned()
            .zip(l.split(',').map(|s| s.trim().to_owned()))
            .collect()
    })
    .collect()
}

fn parse_date(s: &str) -> Date {
    let p: Vec<&str> = s.split('-').collect();
    let m = time::Month::try_from(p[1].parse::<u8>().expect("month")).expect("month");
    Date::from_calendar_date(p[0].parse().expect("year"), m, p[2].parse().expect("day"))
        .expect("date")
}

fn num(s: &str) -> i64 {
    s.parse().expect("number")
}

fn vab_code(all: &[String], golden: &str, opening: bool) -> String {
    let mut cur: String = match (golden, opening) {
        ("421", true) => "4211".into(),
        ("421", false) => "4212".into(),
        (g, _) => g.to_owned(),
    };
    loop {
        let mut kids: Vec<&String> = all
            .iter()
            .filter(|c| c.len() > cur.len() && c.starts_with(&cur))
            .collect();
        kids.sort_by_key(|c| (c.len(), (*c).clone()));
        match kids.first() {
            Some(k) => cur = (*k).clone(),
            None => return cur,
        }
    }
}

fn under(nets: &HashMap<String, i64>, golden: &str) -> i64 {
    nets.iter()
        .filter(|(c, _)| c.starts_with(golden))
        .map(|(_, v)| *v)
        .sum()
}

#[tokio::test]
async fn golden_a_closing_balances_match_the_independent_expected_values() {
    let env = env_with(false).await;
    let all: Vec<String> = env
        .db
        .catalog_ops()
        .list_accounts(&env.admin)
        .await
        .expect("accounts")
        .into_iter()
        .map(|a| a.code.as_str().to_owned())
        .collect();

    let mut objs = HashMap::new();
    for p in read_rows("input/parties.csv") {
        let id = env.object(&p["party"], &p["kind"]).await;
        objs.insert(p["party"].clone(), id);
    }

    let mut open = Vec::new();
    for r in read_rows("input/opening.csv") {
        let (d, c) = (num(&r["debit"]), num(&r["credit"]));
        let (side, amount) = if d > 0 { ("debit", d) } else { ("credit", c) };
        open.push(OpeningLineInput {
            account: env.account(&vab_code(&all, &r["account"], true)).await,
            side: side.into(),
            amount,
            object_id: objs.get(&r["party"]).copied(),
            currency: None,
            original: None,
            rate: None,
        });
    }
    env.db
        .closing_ops()
        .set_opening(&env.admin, &open)
        .await
        .expect("set opening balances");

    let rows = read_rows("input/vouchers.csv");
    let mut order: Vec<String> = Vec::new();
    let mut by_no: HashMap<String, Vec<&HashMap<String, String>>> = HashMap::new();
    for r in &rows {
        let no = r["voucher_no"].clone();
        if !by_no.contains_key(&no) {
            order.push(no.clone());
        }
        by_no.entry(no).or_default().push(r);
    }
    for no in &order {
        let rs = &by_no[no];
        let date = parse_date(&rs[0]["date"]);
        let mut debits: Vec<(String, Option<String>, i64)> = Vec::new();
        let mut credits: Vec<(String, Option<String>, i64)> = Vec::new();
        for r in rs {
            let party = (!r["party"].is_empty()).then(|| r["party"].clone());
            let (d, c) = (num(&r["debit"]), num(&r["credit"]));
            if d > 0 {
                debits.push((r["account"].clone(), party.clone(), d));
            }
            if c > 0 {
                credits.push((r["account"].clone(), party, c));
            }
        }
        let mut lines = Vec::new();
        let (mut i, mut j) = (0, 0);
        while i < debits.len() && j < credits.len() {
            let take = debits[i].2.min(credits[j].2);
            let mut l = line(
                &vab_code(&all, &debits[i].0, false),
                &vab_code(&all, &credits[j].0, false),
                take,
            );
            l.debit_object = debits[i].1.as_ref().and_then(|p| objs.get(p).copied());
            l.credit_object = credits[j].1.as_ref().and_then(|p| objs.get(p).copied());
            lines.push(l);
            debits[i].2 -= take;
            credits[j].2 -= take;
            if debits[i].2 == 0 {
                i += 1;
            }
            if credits[j].2 == 0 {
                j += 1;
            }
        }
        let mut v = voucher("PKT", date, lines);
        v.memo = rs[0]["description"].clone();
        env.db
            .save_and_post(&env.admin, &v, Some(no))
            .await
            .unwrap_or_else(|e| panic!("voucher {no} failed: {e:?}"));
    }

    let nets = env.nets().await;
    let mut mismatches = Vec::new();
    for r in read_rows("expected/trial_balance.csv") {
        let expected = num(&r["close_debit"]) - num(&r["close_credit"]);
        let got = under(&nets, &r["account"]);
        if got != expected {
            mismatches.push(format!(
                "{}: VAB {} vs expected {}",
                r["account"], got, expected
            ));
        }
    }
    assert!(mismatches.is_empty(), "golden A differs: {mismatches:#?}");
    let mut c = env.db.write_conn().await.expect("conn");
    let party_rows: Vec<(String, String, i64)> = sqlx::query_as(
        "SELECT a.code, o.code, SUM(CASE l.side WHEN 'D' THEN l.amount ELSE -l.amount END) \
         FROM ledger_line l JOIN account a ON a.id = l.account_id \
         JOIN accounting_object o ON o.id = l.object_id GROUP BY a.code, o.code",
    )
    .fetch_all(&mut *c)
    .await
    .expect("party balances");
    drop(c);
    let mut party_diff = Vec::new();
    for r in read_rows("expected/party_balances.csv") {
        let expected = num(&r["close_debit"]) - num(&r["close_credit"]);
        let got: i64 = party_rows
            .iter()
            .filter(|(a, o, _)| a.starts_with(&r["account"]) && *o == r["party"])
            .map(|(_, _, v)| *v)
            .sum();
        if got != expected {
            party_diff.push(format!(
                "{} / {}: VAB {} vs expected {}",
                r["account"], r["party"], got, expected
            ));
        }
    }
    assert!(
        party_diff.is_empty(),
        "party balances differ: {party_diff:#?}"
    );
    env.verify_clean().await;
}

const NHOM_TK: [&str; 34] = [
    "111", "112", "131", "133", "1381", "1388", "141", "152", "153", "155", "156", "211", "214",
    "242", "331", "3331", "3334", "3335", "334", "335", "3382", "3383", "3384", "3386", "341",
    "411", "421", "511", "515", "521", "632", "635", "641", "642",
];
const NHOM_TK_KHAC: [&str; 4] = ["711", "811", "821", "911"];

fn goc() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/golden")
}

#[derive(Debug)]
struct Lech {
    bo: String,
    bao_cao: String,
    ma: String,
    vab: String,
    mong: String,
}

struct Ket {
    bo: String,
    lech: Vec<Lech>,
    phu: Value,
}

impl Ket {
    fn them(&mut self, bao_cao: &str, ma: &str, vab: impl ToString, mong: impl ToString) {
        let (vab, mong) = (vab.to_string(), mong.to_string());
        if vab != mong {
            self.lech.push(Lech {
                bo: self.bo.clone(),
                bao_cao: bao_cao.into(),
                ma: ma.into(),
                vab,
                mong,
            });
        }
    }

    fn so_bang(&mut self, bao_cao: &str, vab: &BTreeMap<String, i64>, mong: &Value, du: bool) {
        let mong = mong.as_object().expect("bảng mong đợi");
        for (ma, v) in mong {
            let v = v.as_i64().expect("số");
            self.them(bao_cao, ma, vab.get(ma).copied().unwrap_or(0), v);
        }
        if du {
            for (ma, v) in vab {
                if *v != 0 && !mong.contains_key(ma) {
                    self.them(bao_cao, ma, v, 0);
                }
            }
        }
    }
}

fn thay(v: &Value, biet: &HashMap<String, Value>) -> Value {
    match v {
        Value::String(s) if s.starts_with("{{") && s.ends_with("}}") => biet
            .get(&s[2..s.len() - 2])
            .unwrap_or_else(|| panic!("chưa biết {s}"))
            .clone(),
        Value::Array(a) => Value::Array(a.iter().map(|x| thay(x, biet)).collect()),
        Value::Object(o) => {
            Value::Object(o.iter().map(|(k, x)| (k.clone(), thay(x, biet))).collect())
        }
        _ => v.clone(),
    }
}

fn thay_duong(p: &str, biet: &HashMap<String, Value>) -> String {
    let mut p = p.to_owned();
    while let Some(i) = p.find("{{") {
        let j = i + p[i..].find("}}").expect("đóng ngoặc");
        let v = &biet[&p[i + 2..j]];
        let v = v.as_str().map_or_else(|| v.to_string(), str::to_owned);
        p.replace_range(i..j + 2, &v);
    }
    p
}

async fn bang_chi_tieu(api: &Api, ma: &str, tu: &str, den: &str) -> BTreeMap<String, i64> {
    let v = api
        .ok(
            "GET",
            &format!("/api/v1/reports/statements/{ma}?from={tu}&to={den}"),
            None,
        )
        .await;
    v["rows"]
        .as_array()
        .expect("rows")
        .iter()
        .map(|r| {
            (
                r["code"].as_str().expect("code").to_owned(),
                r["values"][0].as_i64().unwrap_or(0),
            )
        })
        .collect()
}

async fn so_du_theo_nhom(api: &Api, tu: &str, den: &str, ket: &mut Ket, mong: &Value) {
    let v = api
        .ok(
            "GET",
            &format!("/api/v1/reports/trial-balance?from={tu}&to={den}"),
            None,
        )
        .await;
    ket.them("CDPS", "can", &v["balanced"], true);
    let rows: Vec<(String, i64)> = v["rows"]
        .as_array()
        .expect("rows")
        .iter()
        .map(|r| {
            (
                r["code"].as_str().expect("code").to_owned(),
                r["close_debit"].as_i64().unwrap_or(0) - r["close_credit"].as_i64().unwrap_or(0),
            )
        })
        .collect();
    let nhom = |ma: &str| {
        NHOM_TK
            .iter()
            .chain(&NHOM_TK_KHAC)
            .find(|p| ma.starts_with(**p))
            .map_or_else(|| ma.to_owned(), |p| (*p).to_owned())
    };
    let mut vab: BTreeMap<String, i64> = BTreeMap::new();
    for (ma, v) in &rows {
        if !rows
            .iter()
            .any(|(c, _)| c != ma && c.starts_with(ma.as_str()))
        {
            *vab.entry(nhom(ma)).or_default() += v;
        }
    }
    let mut bang: BTreeMap<String, i64> = BTreeMap::new();
    for (ma, v) in mong.as_object().expect("số dư") {
        *bang.entry(nhom(ma)).or_default() += v.as_i64().expect("số");
    }
    let tat_ca: BTreeSet<&String> = vab.keys().chain(bang.keys()).collect();
    for ma in tat_ca {
        ket.them(
            "CDPS",
            ma,
            vab.get(ma).copied().unwrap_or(0),
            bang.get(ma).copied().unwrap_or(0),
        );
    }
}

async fn to_khai(api: &Api, tu: &str, den: &str) -> BTreeMap<String, i64> {
    let v = api
        .ok(
            "GET",
            &format!("/api/v1/reports/vat/return-01gtgt?from={tu}&to={den}"),
            None,
        )
        .await;
    let mut m = BTreeMap::new();
    for r in v["rows"].as_array().expect("rows") {
        for o in [&r["value"], &r["tax"]] {
            if let Some(ma) = o["code"].as_str() {
                m.insert(ma.to_owned(), o["amount"].as_i64().unwrap_or(0));
            }
        }
    }
    m
}

async fn so_bao_cao(api: &Api, bo: &Value, ket: &mut Ket) {
    let (ky, mong) = (&bo["ky"], &bo["mong_doi"]);
    let (tu, den) = (ky["tu"].as_str().unwrap(), ky["den"].as_str().unwrap());
    so_du_theo_nhom(api, tu, den, ket, &mong["so_du"]).await;
    let b01 = bang_chi_tieu(api, "B01", tu, den).await;
    let so = |ma: &str| mong["B01"][ma].as_i64().expect("số");
    ket.them(
        "B01",
        "tai_san-nguon_von",
        b01.get("280").copied().unwrap_or(0) - b01.get("440").copied().unwrap_or(0),
        so("280") - so("440"),
    );
    ket.so_bang("B01", &b01, &mong["B01"], true);
    let b02 = bang_chi_tieu(api, "B02", tu, den).await;
    ket.so_bang("B02", &b02, &mong["B02"], true);
    for (thang, m) in mong["B02_thang"].as_object().expect("B02 tháng") {
        let v = bang_chi_tieu(api, "B02", &format!("{thang}-01"), &cuoi_thang(thang)).await;
        ket.so_bang(&format!("B02 {thang}"), &v, m, true);
    }
    let b03 = bang_chi_tieu(api, "B03", tu, den).await;
    ket.so_bang("B03", &b03, &mong["B03"], true);
    let b03g = bang_chi_tieu(api, "B03G", tu, den).await;
    for (ma, truc_tiep) in [
        ("14", "04"),
        ("50", "50"),
        ("60", "60"),
        ("61", "61"),
        ("70", "70"),
    ] {
        let vab = b03g.get(ma).copied().unwrap_or(0);
        ket.them("B03G", ma, vab, &mong["B03"][truc_tiep]);
    }
    ket.them("B03G", "45", b03g.get("45").copied().unwrap_or(0), 0);
    for (thang, m) in mong["01GTGT"].as_object().expect("tờ khai") {
        let den_thang = cuoi_thang(thang);
        let v = to_khai(api, &format!("{thang}-01"), &den_thang).await;
        ket.so_bang(&format!("01GTGT {thang}"), &v, m, false);
    }
    let ton = api
        .ok(
            "GET",
            &format!("/api/v1/stock/summary?from={tu}&to={den}"),
            None,
        )
        .await;
    let mut vab: HashMap<String, (f64, i64)> = HashMap::new();
    for r in ton.as_array().expect("tồn kho") {
        let e = vab
            .entry(r["item"].as_str().unwrap().to_owned())
            .or_default();
        e.0 += r["closing_qty"].as_str().unwrap().parse::<f64>().unwrap();
        e.1 += r["closing_amount"].as_i64().unwrap();
    }
    for (ma, m) in mong["ton_kho"].as_object().expect("tồn kho mong đợi") {
        let (sl, tien) = vab.get(ma).copied().unwrap_or((0.0, 0));
        ket.them(
            "ton_kho",
            &format!("{ma} sl"),
            sl,
            m["sl"].as_f64().unwrap(),
        );
        ket.them(
            "ton_kho",
            &format!("{ma} tien"),
            tien,
            m["tien"].as_i64().unwrap(),
        );
    }
}

fn cuoi_thang(thang: &str) -> String {
    let y: i32 = thang[..4].parse().unwrap();
    let m = time::Month::try_from(thang[5..7].parse::<u8>().unwrap()).unwrap();
    format!("{thang}-{:02}", m.length(y))
}

async fn chay_bo(bo: Value) -> Ket {
    let ten = bo["ten"].as_str().expect("tên bộ").to_owned();
    let mut ket = Ket {
        bo: ten,
        lech: Vec::new(),
        phu: bo["mong_doi"]["phu"].clone(),
    };
    let mut api = Api::bare("golden");
    api.ok(
        "POST",
        "/api/v1/setup/data-files",
        Some(json!({
            "code": "acme", "company_name": "Công ty Bộ số liệu", "tax_code": "0101234567", "address": "Hà Nội",
            "books_start_date": "2026-01-01", "foreign_enabled": true,
            "admin_username": "admin", "admin_password": "matkhau-123"
        })),
    )
    .await;
    api.login("admin", "matkhau-123").await;
    let mut biet: HashMap<String, Value> = HashMap::new();
    for a in api
        .ok("GET", "/api/v1/accounts", None)
        .await
        .as_array()
        .expect("accounts")
    {
        biet.insert(
            format!("tk:{}", a["code"].as_str().unwrap()),
            a["id"].clone(),
        );
    }
    let mut truoc_ket_chuyen = Vec::new();
    for (i, b) in bo["buoc"].as_array().expect("bước").iter().enumerate() {
        let kiem = &b["kiem"];
        if kiem["loai"] == "b02_truoc_ket_chuyen" {
            let (tu, den) = (
                kiem["tu"].as_str().unwrap().to_owned(),
                kiem["den"].as_str().unwrap().to_owned(),
            );
            let so = bang_chi_tieu(&api, "B02", &tu, &den).await;
            truoc_ket_chuyen.push((tu, den, so));
        }
        let duong = thay_duong(b["p"].as_str().unwrap(), &biet);
        let than = (!b["b"].is_null()).then(|| thay(&b["b"], &biet));
        let (s, v) = api.call(b["m"].as_str().unwrap(), &duong, than).await;
        if s != axum::http::StatusCode::OK {
            ket.them(
                "nhap",
                &format!("buoc {i} {duong}"),
                format!("{s} {v}"),
                "200",
            );
            return ket;
        }
        if let Some(lay) = b["lay"].as_object() {
            for (ten, duong_dan) in lay {
                let x = duong_dan
                    .as_str()
                    .unwrap()
                    .split('.')
                    .fold(&v, |x, k| &x[k]);
                assert!(!x.is_null(), "không thấy {duong_dan} trong {v}");
                biet.insert(format!("id:{ten}"), x.clone());
            }
        }
        if kiem["loai"] == "bang_luong" {
            let thang = kiem["thang"].as_str().unwrap();
            for m in bo["mong_doi"]["bang_luong"][thang]
                .as_array()
                .expect("bảng lương mong đợi")
            {
                let ma = m["ma"].as_str().unwrap();
                let dong = v["lines"]
                    .as_array()
                    .expect("lines")
                    .iter()
                    .find(|l| l["code"] == ma)
                    .unwrap_or(&Value::Null);
                let bh = ["emp_bhxh", "emp_bhyt", "emp_bhtn"]
                    .iter()
                    .map(|k| dong[*k].as_i64().unwrap_or(0))
                    .sum::<i64>();
                let bao_cao = format!("luong {thang}");
                ket.them(&bao_cao, &format!("{ma} bao_hiem"), bh, &m["bao_hiem"]);
                ket.them(&bao_cao, &format!("{ma} thue"), &dong["pit"], &m["thue"]);
                ket.them(
                    &bao_cao,
                    &format!("{ma} thuc_linh"),
                    &dong["net"],
                    &m["thuc_linh"],
                );
            }
        }
    }
    so_bao_cao(&api, &bo, &mut ket).await;
    for (tu, den, truoc) in truoc_ket_chuyen {
        let sau = bang_chi_tieu(&api, "B02", &tu, &den).await;
        for (ma, v) in &truoc {
            ket.them(
                &format!("B02 sau ket chuyen {}", &tu[..7]),
                ma,
                sau.get(ma).copied().unwrap_or(0),
                v,
            );
        }
    }
    ket
}

fn da_biet() -> Vec<[String; 4]> {
    let text = std::fs::read_to_string(goc().join("lech-da-biet.csv")).unwrap_or_default();
    text.lines()
        .skip(1)
        .filter(|l| !l.trim().is_empty())
        .map(|l| {
            let mut c = l.split(',').map(|s| s.trim().to_owned());
            std::array::from_fn(|_| c.next().expect("cột"))
        })
        .collect()
}

fn khop(mau: &str, v: &str) -> bool {
    mau.strip_suffix('*').map_or(mau == v, |p| v.starts_with(p))
}

async fn chay_va_kiem(tep: Vec<PathBuf>) {
    let biet = da_biet();
    let mut da_dung = vec![false; biet.len()];
    let so_bo = tep.len();
    let mut ngoai = Vec::new();
    let mut trong = 0;
    for nhom in tep.chunks(4) {
        let mut viec = tokio::task::JoinSet::new();
        for t in nhom {
            let bo: Value = serde_json::from_str(&std::fs::read_to_string(t).expect("tệp bộ sổ"))
                .expect("JSON");
            viec.spawn(chay_bo(bo));
        }
        while let Some(k) = viec.join_next().await {
            let k = k.expect("một bộ sổ làm kiểm thử dừng");
            let mut co = false;
            for l in k.lech {
                let dong = biet.iter().position(|[b, c, m, bang]| {
                    khop(b, &l.bo)
                        && khop(c, &l.bao_cao)
                        && khop(m, &l.ma)
                        && (bang == "*"
                            || l.vab.parse::<i64>().is_ok_and(|v| {
                                k.phu[&l.bao_cao][bang.as_str()].as_i64() == Some(v)
                            }))
                });
                if let Some(i) = dong {
                    da_dung[i] = true;
                    trong += 1;
                } else {
                    co = true;
                    ngoai.push(l);
                }
            }
            if co {
                println!("LỆCH ở bộ {}", k.bo);
            }
        }
    }
    println!(
        "{so_bo} bộ sổ: {trong} chỗ lệch đã biết, {} chỗ lệch mới",
        ngoai.len()
    );
    if so_bo >= 100 {
        for (dong, dung) in biet.iter().zip(&da_dung) {
            if !dung && dong[0].starts_with("sinh") {
                println!(
                    "Dòng không còn khớp bộ nào (phiếu sửa đã gộp thì xóa khỏi lech-da-biet.csv): {dong:?}"
                );
            }
        }
    }
    let in_ra: Vec<String> = ngoai
        .iter()
        .take(60)
        .map(|l| {
            format!(
                "{} | {} {}: VAB {} | bảng tính {}",
                l.bo, l.bao_cao, l.ma, l.vab, l.mong
            )
        })
        .collect();
    assert!(
        ngoai.is_empty(),
        "{} chỗ lệch ngoài danh sách đã biết:\n{}",
        ngoai.len(),
        in_ra.join("\n")
    );
}

fn tep_json(thu_muc: &std::path::Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(thu_muc)
        .map(|d| {
            d.map(|e| e.expect("tệp").path())
                .filter(|p| p.extension().is_some_and(|x| x == "json"))
                .collect()
        })
        .unwrap_or_default();
    v.sort();
    v
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn gov_002_datasets_match_the_independent_calculator() {
    chay_va_kiem(
        ["A", "B", "C", "D", "E", "F", "TT45"]
            .map(|b| goc().join(b).join("bo.json"))
            .to_vec(),
    )
    .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn gov_002_generated_books_match_the_independent_calculator() {
    let thu_muc =
        std::env::var_os("VAB_GOLDEN_DIR").map_or_else(|| goc().join("luu"), PathBuf::from);
    chay_va_kiem(tep_json(&thu_muc)).await;
}
