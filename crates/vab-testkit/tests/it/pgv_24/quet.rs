use super::*;
use std::fmt::Write as _;
use vab_api::gate::{ENDPOINTS, Endpoint, Gate};

const Q: &str = "from=2026-01-01&to=2026-12-31&date=2026-12-31&as_of=2026-12-31&month=2026-03&year=2026&account=131&object=KH1\
     &gl_account=111&item=H1&warehouse=K1&direction=input&kind=purchase&form=S35-DN&prefix=6&type=PC&line=1&limit=500\
     &invoice_no=0000102&seller=0101234567&number=0000102&q=BIMATHAI&page_size=500";
const KINDS: &[&str] = &[
    "purchase",
    "sale",
    "department",
    "cash",
    "receipts",
    "input",
    "output",
    "issue",
];

const OUTSIDE: &[&str] = &[
    "/api/v1/gdt/captcha",
    "/api/v1/gdt/login",
    "/api/v1/gdt/sync",
    "/api/v1/gdt/query",
    "/api/v1/gdt/detail",
    "/api/v1/gdt/tvan/",
    "/api/v1/gdt/invoices/{id}/fetch-xml",
    "/api/v1/ai/settings/test",
];

fn paths(ep: &Endpoint, s: &S) -> Vec<String> {
    let mut out = vec![ep.path.to_owned()];
    for (name, values) in [
        (
            "{id}",
            s.two
                .values()
                .cloned()
                .chain((1..4).map(|i| i.to_string()))
                .collect::<Vec<_>>(),
        ),
        ("{voucher_id}", vec![s.two["mua"].clone()]),
        (
            "{code}",
            ["B01", "B02", "B03", "KH1", "H1", "CN2"]
                .map(String::from)
                .to_vec(),
        ),
        ("{statement}", vec!["B02".into()]),
        ("{list}", vec!["unit".into()]),
        (
            "{action}",
            ["submit", "self_post", "unpost", "cancel", "delete"]
                .map(String::from)
                .to_vec(),
        ),
        ("{key}", ["period", "grid"].map(String::from).to_vec()),
        ("{month}", vec!["2026-03".into()]),
        ("{date}", vec!["2026-03-31".into()]),
        ("{currency}", vec!["USD".into()]),
        ("{employee}", vec!["1".into()]),
        ("{rid}", vec!["1".into()]),
        ("{extra_id}", vec!["1".into()]),
        ("{version}", vec!["1".into()]),
        ("{section}", vec!["I".into()]),
        ("{file}", vec!["x.vab".into()]),
        (
            "{kind}",
            [
                "trial-balance",
                "journal",
                "ledger",
                "by-dimension",
                "deposit-book",
                "deposit-summary",
                "cash-book",
                "vat-input",
                "vat-output",
                "gtgt01",
                "s61",
                "tndn03",
                "kk05",
                "qtt05",
                "b09",
                "b09a",
                "B01",
                "B02",
                "B03",
                "B03G",
                "object",
                "department",
            ]
            .map(String::from)
            .to_vec(),
        ),
    ] {
        if ep.path.contains(name) {
            out = out
                .iter()
                .flat_map(|p| values.iter().map(|v| p.replace(name, v)))
                .collect();
        }
    }
    out
}

fn readable(bytes: &[u8]) -> String {
    if !bytes.starts_with(b"PK") {
        return String::from_utf8_lossy(bytes).into_owned();
    }
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut all = String::new();
    for i in 0..zip.len() {
        let _ = std::io::Read::read_to_string(&mut zip.by_index(i).unwrap(), &mut all);
    }
    all
}

async fn traces(s: &S) -> Vec<String> {
    let all = s
        .text(
            "SELECT GROUP_CONCAT(x, '|') FROM (\
             SELECT lower(substr(h,1,8)||'-'||substr(h,9,4)||'-'||substr(h,13,4)||'-'||substr(h,17,4)||'-'||substr(h,21)) AS x \
               FROM (SELECT hex(v.id) AS h FROM voucher v JOIN branch b ON b.id = v.branch_id WHERE b.code = 'CN2') \
             UNION SELECT v.voucher_no FROM voucher v JOIN branch b ON b.id = v.branch_id WHERE b.code = 'CN2' \
             UNION SELECT d.doc_no FROM stock_doc d JOIN voucher v ON v.id = d.voucher_id JOIN branch b ON b.id = v.branch_id \
               WHERE b.code = 'CN2')",
        )
        .await;
    let mut all: Vec<String> = all.split('|').map(str::to_owned).collect();
    assert!(all.len() > 8, "{all:?}");
    all.push(SECRET.into());
    all.push("0000202".into());
    all
}

async fn untouched(s: &S) -> String {
    s.text(
        "SELECT (SELECT GROUP_CONCAT(v.voucher_no || v.status || v.version || v.memo, '|') FROM voucher v JOIN branch b ON b.id = v.branch_id WHERE b.code = 'CN2') \
         || '#' || (SELECT GROUP_CONCAT(hex(l.voucher_id) || l.line_no || l.amount, '|') FROM voucher_line l JOIN voucher v ON v.id = l.voucher_id JOIN branch b ON b.id = v.branch_id WHERE b.code = 'CN2') \
         || '#' || (SELECT GROUP_CONCAT(e.entry_no || ':' || e.voided, '|') FROM ledger_entry e JOIN voucher v ON v.id = e.voucher_id JOIN branch b ON b.id = v.branch_id WHERE b.code = 'CN2') \
         || '#' || (SELECT GROUP_CONCAT(m.id || ':' || m.qty || ':' || COALESCE(m.amount, 0), '|') FROM stock_move m JOIN voucher v ON v.id = m.voucher_id JOIN branch b ON b.id = v.branch_id WHERE b.code = 'CN2') \
         || '#' || (SELECT GROUP_CONCAT(d.doc_no || d.status || d.version, '|') FROM stock_doc d JOIN voucher v ON v.id = d.voucher_id JOIN branch b ON b.id = v.branch_id WHERE b.code = 'CN2') \
         || '#' || (SELECT GROUP_CONCAT(t.net_amount || t.invoice_no, '|') FROM trade_doc t JOIN voucher v ON v.id = t.voucher_id JOIN branch b ON b.id = v.branch_id WHERE b.code = 'CN2')",
    )
    .await
}

fn gate_of(ep: &Endpoint) -> String {
    match ep.gate {
        Gate::Public => "Public".into(),
        Gate::Auth => "Auth".into(),
        Gate::Admin => "Admin".into(),
        Gate::Perm(f, _) => f.as_str().to_owned(),
    }
}

#[tokio::test]
async fn sec_008_no_route_gives_or_touches_a_foreign_voucher() {
    let (s, lan) = site("p24_scan").await;
    let who = Api {
        app: s.api.app.clone(),
        token: lan,
    };
    let traces = traces(&s).await;
    let before = untouched(&s).await;
    let (mut leaks, mut table, mut calls) = (Vec::new(), String::new(), 0);
    for ep in ENDPOINTS {
        if ep.gate == Gate::Public
            || ep.path.contains("/auth/")
            || OUTSIDE.iter().any(|p| ep.path.starts_with(p))
        {
            continue;
        }
        let (mut answers, mut leaked) = (std::collections::BTreeMap::new(), false);
        let read = ep.method == "GET";
        for p in paths(ep, &s) {
            let kinds: &[&str] = if read { KINDS } else { &["purchase"] };
            for kind in kinds {
                let q = Q.replace("kind=purchase", &format!("kind={kind}"));
                let url = format!("{p}?{q}");
                let body = (!read && ep.raw_body.is_none()).then(
                    || json!({ "reason": "x", "ids": [s.two["nhap"]], "voucher_id": s.two["mua"] }),
                );
                let (st, bytes, _) = who.bytes(ep.method, &url, body).await;
                calls += 1;
                let text = readable(&bytes);
                let code = serde_json::from_slice::<Value>(&bytes)
                    .ok()
                    .and_then(|v| v["code"].as_str().map(str::to_owned))
                    .filter(|_| !st.is_success())
                    .unwrap_or_default();
                *answers
                    .entry(format!("{} {code}", st.as_u16()).trim().to_owned())
                    .or_insert(0) += 1;
                if st.is_success()
                    && let Some(t) = traces.iter().find(|t| text.contains(t.as_str()))
                {
                    leaked = true;
                    leaks.push(format!("{} {url}: có {t}", ep.method));
                }
                if st.is_server_error() {
                    leaks.push(format!("{} {url}: {st} {text}", ep.method));
                }
                if !p.contains("{") && !read {
                    break;
                }
            }
        }
        let said: Vec<String> = answers.iter().map(|(k, n)| format!("{k} ×{n}")).collect();
        let _ = writeln!(
            table,
            "{}\t{}\t{}\t{}\t{}\t{}",
            ep.method,
            ep.path,
            gate_of(ep),
            ep.flags
                .iter()
                .map(|f| f.name())
                .collect::<Vec<_>>()
                .join(","),
            said.join("; "),
            if leaked { "HỞ" } else { "kín" }
        );
    }
    if let Ok(file) = std::env::var("PGV24_OUT") {
        std::fs::write(file, table).unwrap();
    }
    leaks.sort();
    leaks.dedup_by_key(|l| l.split('?').next().unwrap_or_default().to_owned());
    assert!(
        leaks.is_empty(),
        "{calls} lần gọi, hở {}:\n{}",
        leaks.len(),
        leaks.join("\n")
    );
    assert_eq!(untouched(&s).await, before, "dữ liệu của CN2 bị đổi");
}
