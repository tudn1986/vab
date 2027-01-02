use serde_json::{Value, json};
use std::collections::HashMap;
use vab_app::ports::VoucherFilter;
use vab_assistant::mask::{HIDDEN, Masker, Person};
use vab_assistant::preview::{Check, PreviewInvoice, PreviewVoucher};
use vab_assistant::turn::{Host, HostResult};
use vab_domain::dates::parse_date;
use vab_domain::period::Period;
use vab_domain::permission::{Action, Actor, Function};
use vab_domain::{Account, AccountingObject, ObjectId, ObjectRole};
use vab_reports::books::{self, BookOptions};
use vab_reports::preclose;
use vab_store_sqlite::{Db, LedgerSnapshot};

pub struct DbHost {
    pub db: Db,
    pub actor: Actor,
    pub masker: Masker,
    accounts: Option<Vec<Account>>,
    objects: Option<Vec<AccountingObject>>,
    periods: Option<Vec<Period>>,
}

pub fn function_of_type(t: &str) -> Function {
    match t {
        "PT" => Function::CashReceipt,
        "PC" => Function::CashPayment,
        "BC" => Function::BankCredit,
        "BN" => Function::BankDebit,
        _ => Function::GeneralJournal,
    }
}

fn fold(s: &str) -> String {
    s.to_lowercase()
}

fn hit(q: &str, fields: &[&str]) -> bool {
    let q = fold(q.trim());
    q.is_empty() || fields.iter().any(|f| fold(f).contains(&q))
}

fn date_arg(v: &Value, k: &str) -> Result<time::Date, String> {
    let s = v[k].as_str().unwrap_or("").trim();
    let n = vab_assistant::preview::norm_date(s)?;
    parse_date(&n).map_err(|e| e.to_string())
}

fn err(e: vab_app::AppError) -> String {
    e.message_vi
}

fn mask_reader(user: &Actor) -> Actor {
    let see = [Function::Payroll, Function::Employees, Function::Objects];
    let grants = see.into_iter().map(|f| (f, Action::USE)).collect();
    Actor::new(user.user_id, &user.username, false, false, grants)
}

pub async fn people(db: &Db, user: &Actor) -> Vec<Person> {
    let user = &mask_reader(user);
    let mut out: Vec<Person> = Vec::new();
    if let Ok(list) = db.payroll().list_employees(user, None).await {
        for e in list {
            out.push(Person {
                code: e.code.clone(),
                name: e.name.clone(),
                ids: [e.tax_code, e.id_number, e.bhxh_no]
                    .into_iter()
                    .filter(|s| !s.is_empty())
                    .collect(),
            });
        }
    }
    if let Ok(list) = db.catalog_ops().list_objects(user).await {
        for o in list
            .into_iter()
            .filter(|o| o.has_role(ObjectRole::Employee))
        {
            let ids: Vec<String> = Some(o.tax_code)
                .filter(|s| !s.is_empty())
                .into_iter()
                .collect();
            match out.iter_mut().find(|p| p.code == o.code) {
                Some(p) => p.ids.extend(ids),
                None => out.push(Person {
                    code: o.code.clone(),
                    name: o.name.clone(),
                    ids,
                }),
            }
        }
    }
    out
}

impl DbHost {
    pub fn new(db: Db, actor: Actor, masker: Masker) -> DbHost {
        DbHost {
            db,
            actor,
            masker,
            accounts: None,
            objects: None,
            periods: None,
        }
    }

    async fn accounts(&mut self) -> Result<&Vec<Account>, String> {
        if self.accounts.is_none() {
            self.accounts = Some(
                self.db
                    .catalog_ops()
                    .list_accounts(&self.actor)
                    .await
                    .map_err(err)?,
            );
        }
        Ok(self.accounts.as_ref().expect("set above"))
    }

    async fn objects(&mut self) -> Result<&Vec<AccountingObject>, String> {
        if self.objects.is_none() {
            self.objects = Some(
                self.db
                    .catalog_ops()
                    .list_objects(&self.actor)
                    .await
                    .map_err(err)?,
            );
        }
        Ok(self.objects.as_ref().expect("set above"))
    }

    async fn periods(&mut self) -> Result<&Vec<Period>, String> {
        if self.periods.is_none() {
            self.periods = Some(
                self.db
                    .catalog_ops()
                    .list_periods(&self.actor)
                    .await
                    .map_err(err)?,
            );
        }
        Ok(self.periods.as_ref().expect("set above"))
    }

    pub async fn object_by(&mut self, key: &str) -> Result<Option<ObjectId>, String> {
        let k = key.trim();
        if k.is_empty() {
            return Ok(None);
        }
        let list = self.objects().await?;
        Ok(list
            .iter()
            .find(|o| o.code.eq_ignore_ascii_case(k))
            .or_else(|| {
                list.iter()
                    .find(|o| !o.tax_code.is_empty() && o.tax_code == k)
            })
            .map(|o| o.id))
    }

    async fn ledger(&self) -> Result<LedgerSnapshot, String> {
        self.db.ledger_snapshot_for(&self.actor).await.map_err(err)
    }

    fn reports(&self) -> Result<(), String> {
        if self.actor.has(Function::Reports, Action::USE) {
            Ok(())
        } else {
            Err("Trợ lý không có quyền xem sổ, báo cáo trong dữ liệu này.".into())
        }
    }

    async fn tim_doi_tuong(&mut self, q: &str) -> Result<HostResult, String> {
        let m = self.masker.clone();
        let list = self.objects().await?;
        let rows: Vec<Value> = list
            .iter()
            .filter(|o| o.active && hit(q, &[&o.code, &o.name, &o.tax_code]))
            .take(20)
            .map(|o| {
                let roles: Vec<String> = o.roles.iter().map(|r| format!("{:?}", r.role)).collect();
                let tax = if m.enabled && o.has_role(ObjectRole::Employee) && !o.tax_code.is_empty() {
                    HIDDEN
                } else {
                    o.tax_code.as_str()
                };
                json!({ "ma": o.code, "ten": m.mask_text(&o.name), "ma_so_thue": tax, "vai_tro": roles })
            })
            .collect();
        Ok(HostResult {
            value: json!({ "doi_tuong": rows }),
            sources: vec![],
        })
    }

    async fn tim_tai_khoan(&mut self, q: &str) -> Result<HostResult, String> {
        let list = self.accounts().await?;
        let rows: Vec<Value> = list
            .iter()
            .filter(|a| a.active && (a.code.as_str().starts_with(q.trim()) || hit(q, &[&a.name])))
            .take(40)
            .map(|a| {
                let leaf = !list.iter().any(|c| c.parent == Some(a.id));
                json!({ "so": a.code.as_str(), "ten": a.name, "cap": a.level, "hach_toan_duoc": leaf,
                    "can_doi_tuong": a.object_kind.map(|k| format!("{k:?}")) })
            })
            .collect();
        Ok(HostResult {
            value: json!({ "tai_khoan": rows }),
            sources: vec![],
        })
    }

    async fn tim_vat_tu(&mut self, q: &str) -> Result<HostResult, String> {
        let list = self
            .db
            .stock()
            .list_stock_items(&self.actor)
            .await
            .map_err(err)?;
        let rows: Vec<Value> = list
            .iter()
            .filter(|s| s.active && hit(q, &[&s.code, &s.name]))
            .take(30)
            .map(|s| json!({ "ma": s.code, "ten": s.name, "dvt": s.unit, "tk_kho": s.inventory_account }))
            .collect();
        Ok(HostResult {
            value: json!({ "vat_tu": rows }),
            sources: vec![],
        })
    }

    async fn tim_nhan_vien(&mut self, v: &Value) -> Result<HostResult, String> {
        let pay = self.db.payroll();
        let set = pay.payroll_setting(&self.actor).await.map_err(err)?;
        let list = pay.list_employees(&self.actor, None).await.map_err(err)?;
        let q = v["tu_khoa"].as_str().unwrap_or("");
        let g = v["bo_phan"].as_str().unwrap_or("");
        let rows: Vec<Value> = list
            .iter()
            .filter(|e| e.active && hit(q, &[&e.code, &e.group]) && hit(g, &[&e.group]))
            .take(200)
            .map(|e| {
                let acct = match e.group.as_str() {
                    "direct" => &set.acct_direct,
                    "production" => &set.acct_production,
                    "selling" => &set.acct_selling,
                    _ => &set.acct_admin,
                };
                json!({ "ma": e.code, "bo_phan": e.group, "tk_chi_phi": acct, "dong_bao_hiem": e.insured })
            })
            .collect();
        Ok(HostResult {
            value: json!({ "nhan_vien": rows }),
            sources: vec![],
        })
    }

    async fn tim_chung_tu(&mut self, v: &Value) -> Result<HostResult, String> {
        let opt = |k: &str| {
            v[k].as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
        };
        let f = VoucherFilter {
            q: opt("tu_khoa"),
            voucher_type: opt("loai"),
            from: if opt("tu_ngay").is_some() {
                Some(date_arg(v, "tu_ngay")?)
            } else {
                None
            },
            to: if opt("den_ngay").is_some() {
                Some(date_arg(v, "den_ngay")?)
            } else {
                None
            },
            limit: Some(30),
            ..Default::default()
        };
        let list = self
            .db
            .list_vouchers_for(&self.actor, &f)
            .await
            .map_err(err)?;
        let rows: Vec<Value> = list
            .iter()
            .map(|r| json!({ "loai": r.voucher_type, "so": r.voucher_no, "ngay": r.posting_date,
                "dien_giai": self.masker.mask_text(&r.memo), "tong": r.total, "trang_thai": r.status,
                "lien_ket": format!("#/vouchers/{}", r.id) }))
            .collect();
        Ok(HostResult {
            value: json!({ "chung_tu": rows }),
            sources: vec![],
        })
    }

    async fn xem_so_du(&mut self, v: &Value, level: Option<u8>) -> Result<HostResult, String> {
        self.reports()?;
        let (from, to) = (date_arg(v, "tu_ngay")?, date_arg(v, "den_ngay")?);
        let tb = books::trial_balance(
            &self.ledger().await?,
            from,
            to,
            level,
            BookOptions::default(),
        )
        .await
        .map_err(err)?;
        let acct = v["tai_khoan"].as_str().unwrap_or("").trim();
        let mut sources = Vec::new();
        let rows: Vec<Value> = tb
            .rows
            .iter()
            .filter(|r| acct.is_empty() || r.code.starts_with(acct))
            .take(200)
            .map(|r| {
                let a = &r.amounts;
                for (k, x) in [("du_no_dau", a.open_debit), ("du_co_dau", a.open_credit),
                    ("ps_no", a.period_debit), ("ps_co", a.period_credit),
                    ("du_no_cuoi", a.close_debit), ("du_co_cuoi", a.close_credit)] {
                    sources.push((format!("SD:{}.{k}", r.code), x));
                }
                json!({ "tk": r.code, "ten": r.name, "cap": r.level, "du_no_dau": a.open_debit, "du_co_dau": a.open_credit,
                    "ps_no": a.period_debit, "ps_co": a.period_credit, "du_no_cuoi": a.close_debit, "du_co_cuoi": a.close_credit })
            })
            .collect();
        Ok(HostResult {
            value: json!({ "tu": tb.from, "den": tb.to, "dong": rows,
            "trich_dan": "Số dư trích dẫn được dạng SD:<tk>.du_no_cuoi" }),
            sources,
        })
    }

    async fn xem_so_cai(&mut self, v: &Value) -> Result<HostResult, String> {
        self.reports()?;
        let acct = v["tai_khoan"].as_str().unwrap_or("").trim().to_owned();
        let (from, to) = (date_arg(v, "tu_ngay")?, date_arg(v, "den_ngay")?);
        let b = books::general_ledger(
            &self.ledger().await?,
            &acct,
            from,
            to,
            BookOptions::default(),
        )
        .await
        .map_err(err)?;
        let total = b.rows.len();
        let rows: Vec<Value> = b
            .rows
            .iter()
            .take(200)
            .map(|r| json!({ "ngay": r.posting_date, "so": r.voucher_no, "dien_giai": self.masker.mask_text(&r.memo),
                "tk_doi_ung": r.contra_code, "no": r.debit, "co": r.credit,
                "lien_ket": r.voucher_id.as_ref().map(|id| format!("#/vouchers/{id}")) }))
            .collect();
        let s = serde_json::to_value(&b).unwrap_or(Value::Null);
        let mut sources = Vec::new();
        for k in [
            "open_debit",
            "open_credit",
            "period_debit",
            "period_credit",
            "close_debit",
            "close_credit",
        ] {
            if let Some(x) = s[k].as_i64() {
                sources.push((format!("SC:{acct}.{k}"), x));
            }
        }
        Ok(HostResult {
            value: json!({ "tai_khoan": acct, "so_du_va_phat_sinh": { "open_debit": s["open_debit"], "open_credit": s["open_credit"],
                "period_debit": s["period_debit"], "period_credit": s["period_credit"],
                "close_debit": s["close_debit"], "close_credit": s["close_credit"] },
                "so_dong": total, "dong": rows, "trich_dan": "Dạng SC:<tk>.close_debit" }),
            sources,
        })
    }

    async fn chay_kiem_tra(&mut self, ky: &str) -> Result<HostResult, String> {
        let ky = ky.trim();
        let p = self
            .periods()
            .await?
            .iter()
            .find(|p| p.start.to_string().starts_with(ky))
            .cloned()
            .ok_or_else(|| format!("Không có kỳ {ky} trong dữ liệu."))?;
        let cat = self.db.rule_catalog().await.map_err(err)?;
        let r = preclose::pre_close_check(&self.db, &self.actor, &cat, p.id)
            .await
            .map_err(err)?;
        let checks: Vec<Value> = r
            .checks
            .iter()
            .filter(|c| c.outcome == preclose::Outcome::Fail)
            .map(|c| json!({ "ma": c.code, "ten": c.name, "muc": c.level, "thong_bao": self.masker.mask_text(&c.message),
                "chi_tiet": c.details.iter().map(|d| self.masker.mask_text(d)).collect::<Vec<_>>() }))
            .collect();
        Ok(HostResult {
            value: json!({ "ky": ky, "da_khoa": p.locked, "chua_dat": checks,
            "so_kiem_tra": r.checks.len() }),
            sources: vec![],
        })
    }

    async fn kiem_tra_trung(&mut self, v: &Value) -> Result<HostResult, String> {
        let mut out = json!({});
        if let Some(sha) = v["_sha256"].as_str() {
            let d = self.db.ai_drafts_by_sha(sha).await.map_err(err)?;
            out["tep_da_lap_nhap"] = json!(
                d.iter()
                    .map(|x| json!({ "nhan": x.label, "luc": x.created_at,
                "lien_ket": x.voucher_id.as_ref().map(|id| format!("#/vouchers/{id}")) }))
                    .collect::<Vec<_>>()
            );
        }
        if let (Some(day), Some(amt)) = (v["ngay"].as_str(), v["_so_tien"].as_i64()) {
            let day = vab_assistant::preview::norm_date(day)?;
            let memo = v["dien_giai"].as_str().unwrap_or("");
            let s = self
                .db
                .ai_similar_vouchers(&day, amt, memo)
                .await
                .map_err(err)?;
            out["chung_tu_giong"] = json!(
                s.iter()
                    .map(|(id, t, no, memo)| json!({ "loai": t, "so": no,
                "dien_giai": self.masker.mask_text(memo), "lien_ket": format!("#/vouchers/{id}") }))
                    .collect::<Vec<_>>()
            );
        }
        Ok(HostResult {
            value: out,
            sources: vec![],
        })
    }

    async fn checks_of(
        &mut self,
        v: &PreviewVoucher,
        shas: &[String],
    ) -> Result<Vec<Check>, String> {
        let mut out = Vec::new();
        let f = function_of_type(&v.voucher_type);
        out.push(Check::new(
            "quyen",
            self.actor.has(f, Action::CREATE),
            format!(
                "Người hỏi và vai trò Trợ lý AI được lập {}.",
                v.voucher_type
            ),
            true,
        ));
        let day = parse_date(&v.date).map_err(|e| e.to_string())?;
        let per = self
            .periods()
            .await
            .map(|ps| ps.iter().find(|p| p.start <= day && day <= p.end).cloned());
        let (ok, note) = match per {
            Ok(Some(p)) if !p.is_locked_on(day) => {
                (true, format!("Kỳ {} còn mở.", &p.start.to_string()[..7]))
            }
            Ok(Some(_)) => (false, "Ngày chứng từ thuộc kỳ đã khóa.".to_owned()),
            Ok(None) => (
                false,
                "Ngày chứng từ không thuộc kỳ nào của dữ liệu.".to_owned(),
            ),
            Err(e) => (false, e),
        };
        out.push(Check::new("ky_mo", ok, note, true));
        let accts = self.accounts().await?.clone();
        let mut bad = Vec::new();
        let mut need_obj = Vec::new();
        for l in &v.lines {
            for (code, obj) in [(&l.debit, &l.debit_object), (&l.credit, &l.credit_object)] {
                match accts.iter().find(|a| a.code.as_str() == code.as_str()) {
                    None => bad.push(format!("{code} không có")),
                    Some(a) if !a.active => bad.push(format!("{code} ngừng dùng")),
                    Some(a) if accts.iter().any(|c| c.parent == Some(a.id)) => {
                        bad.push(format!("{code} còn tài khoản chi tiết"))
                    }
                    Some(a) if a.object_kind.is_some() && obj.is_empty() && v.object.is_empty() => {
                        need_obj.push(code.clone())
                    }
                    _ => {}
                }
            }
        }
        out.push(Check::new(
            "tai_khoan",
            bad.is_empty(),
            if bad.is_empty() {
                "Tài khoản có và hạch toán được.".to_owned()
            } else {
                bad.join("; ")
            },
            true,
        ));
        need_obj.dedup();
        out.push(Check::new(
            "doi_tuong",
            need_obj.is_empty(),
            if need_obj.is_empty() {
                "Đủ đối tượng.".to_owned()
            } else {
                format!("Thiếu đối tượng cho TK {}.", need_obj.join(", "))
            },
            true,
        ));
        let mut unknown = Vec::new();
        let names: Vec<String> = std::iter::once(v.object.clone())
            .chain(
                v.lines
                    .iter()
                    .flat_map(|l| [l.debit_object.clone(), l.credit_object.clone()]),
            )
            .filter(|s| !s.is_empty())
            .collect();
        for n in names {
            if self.object_by(&n).await?.is_none() && !unknown.contains(&n) {
                unknown.push(n);
            }
        }
        out.push(Check::new(
            "danh_muc",
            unknown.is_empty(),
            if unknown.is_empty() {
                "Đối tượng có trong danh mục.".to_owned()
            } else {
                format!(
                    "Chưa có đối tượng {}: thêm ở danh mục rồi lập lại.",
                    unknown.join(", ")
                )
            },
            true,
        ));
        let similar = self
            .db
            .ai_similar_vouchers(&v.date, v.total, &v.memo)
            .await
            .map_err(err)?;
        out.push(Check::new(
            "trung",
            similar.is_empty(),
            if similar.is_empty() {
                "Không thấy chứng từ cùng ngày, cùng số tiền, cùng diễn giải.".to_owned()
            } else {
                format!(
                    "Có chứng từ giống: {}.",
                    similar
                        .iter()
                        .map(|s| format!("{} {}", s.1, s.2))
                        .collect::<Vec<_>>()
                        .join(", ")
                )
            },
            false,
        ));
        out.extend(self.file_checks(shas).await?);
        Ok(out)
    }

    async fn file_checks(&mut self, shas: &[String]) -> Result<Vec<Check>, String> {
        let mut used: Vec<String> = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for s in shas {
            if !seen.insert(s.as_str()) {
                continue;
            }
            for d in self.db.ai_drafts_by_sha(s).await.map_err(err)? {
                let day = time::OffsetDateTime::parse(
                    &d.created_at,
                    &time::format_description::well_known::Rfc3339,
                )
                .map(|t| {
                    t.to_offset(time::UtcOffset::from_hms(7, 0, 0).unwrap_or(time::UtcOffset::UTC))
                        .date()
                        .to_string()
                })
                .unwrap_or_else(|_| d.created_at.chars().take(10).collect());
                let one = format!("{} (lập ngày {day})", d.label);
                if !used.contains(&one) {
                    used.push(one);
                }
            }
        }
        Ok(vec![Check::new(
            "tep_da_dung",
            used.is_empty(),
            if used.is_empty() {
                "Tệp chưa từng được lập nháp.".to_owned()
            } else {
                format!("Tệp này đã được lập nháp: {}.", used.join(", "))
            },
            false,
        )])
    }
}

impl Host for DbHost {
    async fn lookup(&mut self, tool: &str, input: &Value) -> Result<HostResult, String> {
        let q = input["tu_khoa"].as_str().unwrap_or("").to_owned();
        let mut out = match tool {
            "tim_doi_tuong" => self.tim_doi_tuong(&q).await,
            "tim_vat_tu" => self.tim_vat_tu(&q).await,
            "tim_tai_khoan" => self.tim_tai_khoan(&q).await,
            "tim_nhan_vien" => self.tim_nhan_vien(input).await,
            "tim_chung_tu" => self.tim_chung_tu(input).await,
            "xem_so_du" => self.xem_so_du(input, None).await,
            "xem_so_cai" => self.xem_so_cai(input).await,
            "xem_bao_cao" => match input["loai"].as_str() {
                Some("kiem_tra_khoa_so") => {
                    self.chay_kiem_tra(input["ky"].as_str().unwrap_or("")).await
                }
                _ => self.xem_so_du(input, Some(1)).await,
            },
            "chay_kiem_tra" => self.chay_kiem_tra(input["ky"].as_str().unwrap_or("")).await,
            "kiem_tra_trung" => self.kiem_tra_trung(input).await,
            _ => Err(format!("Không có công cụ {tool}.")),
        }?;
        self.masker.mask_ids(&mut out.value);
        Ok(out)
    }

    async fn check_voucher(&mut self, v: &PreviewVoucher, file_sha: &[String]) -> Vec<Check> {
        match self.checks_of(v, file_sha).await {
            Ok(c) => c,
            Err(e) => vec![Check::new("kiem_tra", false, e, true)],
        }
    }

    async fn check_invoice(&mut self, inv: &PreviewInvoice) -> Vec<Check> {
        let mut out = vec![Check::new(
            "quyen",
            self.actor.has(Function::Trade, Action::CREATE),
            "Người hỏi và vai trò Trợ lý AI được nhập hóa đơn vào hộp chờ nhập.",
            true,
        )];
        out.push(Check::new(
            "so_tien",
            inv.gross.is_some(),
            if inv.gross.is_some() {
                "Hóa đơn có tổng thanh toán."
            } else {
                "Hóa đơn thiếu tổng thanh toán."
            },
            false,
        ));
        match self
            .file_checks(std::slice::from_ref(&inv.file_sha256))
            .await
        {
            Ok(c) => out.extend(c),
            Err(e) => out.push(Check::new("tep_da_dung", false, e, false)),
        }
        out
    }
}

pub fn role_limit(grants: &std::collections::BTreeMap<String, u16>) -> HashMap<Function, Action> {
    let never = Action::APPROVE | Action::POST | Action::UNPOST | Action::UNPOST_ANY;
    let admin = [
        Function::Users,
        Function::Roles,
        Function::Settings,
        Function::PeriodLock,
        Function::PeriodUnlock,
        Function::AiSkills,
    ];
    grants
        .iter()
        .filter_map(|(k, v)| {
            let f = Function::parse(k).ok()?;
            (!admin.contains(&f)).then(|| (f, Action::from_bits_truncate(*v) - never))
        })
        .collect()
}
