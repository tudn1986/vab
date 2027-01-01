use super::*;

async fn set_insurance(api: &Api, run: &Value, id: i64, body: Value) -> (StatusCode, Value) {
    let path = format!("/api/v1/payroll/runs/{}/lines/{id}/insurance", run["id"]);
    api.call("PUT", &path, Some(body)).await
}

fn sums(l: &Value, keys: &[&str]) -> i64 {
    keys.iter().map(|k| l[*k].as_i64().unwrap()).sum()
}

const EMP_INS: [&str; 3] = ["emp_bhxh", "emp_bhyt", "emp_bhtn"];
const ER_INS: [&str; 5] = ["er_bhxh", "er_tnld", "er_bhyt", "er_bhtn", "er_kpcd"];

#[tokio::test]
async fn pay_009_the_accountant_decides_who_is_insured_this_month() {
    let api = Api::setup("pgv09-bh1").await;
    let a = employee(&api, "NV1", json!({ "start_date": "2026-11-23" })).await;
    let b = employee(&api, "NV2", json!({ "tax_code": "8000000002" })).await;
    api.ok(
        "POST",
        "/api/v1/payroll/leaves",
        Some(json!({ "employee_id": b, "kind": "unpaid", "from_date": "2026-11-02", "to_date": "2026-11-28" })),
    )
    .await;
    let run = sheet(&api, "2026-11").await;
    assert!(flags(line(&run, "NV1")).contains(&"insurance_check"));
    assert!(sums(line(&run, "NV1"), &EMP_INS) > 0);
    assert_eq!(sums(line(&run, "NV2"), &EMP_INS), 0);

    let (s, v) = set_insurance(&api, &run, a, json!({ "manual": { "insured": false } })).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let l = line(&v, "NV1");
    assert_eq!(sums(l, &EMP_INS) + sums(l, &ER_INS), 0);
    assert_eq!(l["insured"], false);
    assert!(flags(l).contains(&"insurance_manual") && !flags(l).contains(&"insurance_check"));
    let on = json!({ "manual": { "insured": true, "unemployment": true, "insurance_salary": 5_310_000 } });
    let (s, v) = set_insurance(&api, &run, b, on).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let kept = sums(line(&v, "NV2"), &EMP_INS);
    assert_eq!(kept, 424_800 + 79_650 + 53_100);
    assert!(
        !flags(line(&v, "NV2"))
            .iter()
            .any(|w| w.starts_with("suspended_"))
    );

    let base = format!("/api/v1/payroll/runs/{}", run["id"]);
    api.ok("POST", &format!("{base}/recalc"), Some(json!({})))
        .await;
    let ver = line(&v, "NV1")["version"].clone();
    let v = api
        .ok(
            "PUT",
            &format!("{base}/lines/{a}"),
            Some(json!({ "salary": 8 * M, "expected_version": ver })),
        )
        .await;
    let ver = line(&v, "NV1")["version"].clone();
    let v = api
        .ok(
            "PUT",
            &format!("{base}/lines/{a}/deductions"),
            Some(json!({ "items": [], "expected_version": ver })),
        )
        .await;
    assert_eq!(sums(line(&v, "NV1"), &EMP_INS), 0);
    assert_eq!(sums(line(&v, "NV2"), &EMP_INS), kept);
    post_sheet(&api, &v).await;
    let rep = api
        .ok(
            "GET",
            "/api/v1/payroll/insurance-report?month=2026-11",
            None,
        )
        .await;
    let codes: Vec<&Value> = rep["rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| &r["code"])
        .collect();
    assert_eq!(codes, [&json!("NV2")]);
    let (s, _) = set_insurance(
        &api,
        &run,
        a,
        json!({ "manual": null, "expected_version": 9 }),
    )
    .await;
    assert_eq!(s, StatusCode::CONFLICT);
}

#[tokio::test]
async fn pay_009_the_accountant_enters_the_insurance_amounts() {
    let api = Api::setup("pgv09-bh2").await;
    let a = employee(&api, "NV1", json!({ "base_salary": 60 * M })).await;
    let run = sheet(&api, "2026-11").await;
    let before = line(&run, "NV1").clone();
    let body = json!({ "manual": {
        "insured": true, "unemployment": true, "insurance_salary": 6 * M, "emp_bhxh": 500_001, "er_bhxh": 1_000_003,
    }, "expected_version": 1 });
    let (s, v) = set_insurance(&api, &run, a, body).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let l = line(&v, "NV1");
    assert_eq!(
        (&l["emp_bhxh"], &l["er_bhxh"]),
        (&json!(500_001), &json!(1_000_003))
    );
    assert_eq!(
        (&l["emp_bhyt"], &l["emp_bhtn"]),
        (&json!(90_000), &json!(60_000))
    );
    assert_eq!(l["pit_income"], 60 * M - 650_001);
    assert_ne!(l["pit"], before["pit"]);
    let old = json!({ "manual": { "insured": false }, "expected_version": 1 });
    assert_eq!(
        set_insurance(&api, &run, a, old).await.0,
        StatusCode::CONFLICT
    );
    for bad in [
        json!({ "insured": true, "insurance_salary": 6 * M, "emp_bhyt": -1 }),
        json!({ "insured": true }),
    ] {
        let (s, e) = set_insurance(
            &api,
            &run,
            a,
            json!({ "manual": bad, "expected_version": 2 }),
        )
        .await;
        assert_eq!(s, StatusCode::BAD_REQUEST, "{e}");
    }
    let posted = post_sheet(&api, &v).await;
    let p = line(&posted, "NV1");
    assert_eq!((&p["emp_bhxh"], &p["net"]), (&json!(500_001), &l["net"]));
    let log = api
        .ok("GET", "/api/v1/audit/search?q=payroll_insurance_set", None)
        .await;
    assert!(log.to_string().contains("payroll_insurance_set"), "{log}");
}

#[tokio::test]
async fn pay_009_the_entered_insurance_can_be_given_up() {
    let api = Api::setup("pgv09-bh3").await;
    let a = employee(&api, "NV1", json!({})).await;
    let run = sheet(&api, "2026-11").await;
    let was = sums(line(&run, "NV1"), &EMP_INS);
    let off = json!({ "manual": { "insured": false }, "expected_version": 1 });
    let (_, v) = set_insurance(&api, &run, a, off).await;
    assert_eq!(sums(line(&v, "NV1"), &EMP_INS), 0);
    let (s, v) = set_insurance(
        &api,
        &run,
        a,
        json!({ "manual": null, "expected_version": 2 }),
    )
    .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(sums(line(&v, "NV1"), &EMP_INS), was);
    assert!(!flags(line(&v, "NV1")).contains(&"insurance_manual"));
}
