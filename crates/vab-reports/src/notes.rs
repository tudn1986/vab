use crate::restate::{balance_sides, credit_natured, effects_by, turnover_sides};
use serde::Serialize;
use std::collections::BTreeMap;
use time::Date;
use vab_app::AppError;
use vab_app::ledger_read::LedgerRead;
use vab_domain::dates::{format_date, year_before, year_before_end};

pub const REVIEW: &str = "DRAFT: các bảng số liệu tự động từ sổ cái, nhóm tài khoản theo số hiệu thông dụng của Thông tư 99/2025/TT-BTC; thứ tự và tên mục của mẫu B 09-DN CHƯA đối chiếu bản gốc. Phần chữ (đặc điểm hoạt động, chính sách kế toán, các thông tin khác) soạn ở tab \"Phần chữ\"; chưa có các bảng cần dữ liệu ngoài sổ (như phân loại ngắn hạn/dài hạn, tuổi nợ, giá trị hợp lý). Kế toán trưởng phải duyệt trước khi dùng.";

#[derive(Clone, Debug, Default)]
pub struct Acc {
    pub open: i64,
    pub pd: i64,
    pub pc: i64,
    pub pd_nc: i64,
    pub pc_nc: i64,
}

impl Acc {
    fn add(&mut self, o: &Acc) {
        self.open += o.open;
        self.pd += o.pd;
        self.pc += o.pc;
        self.pd_nc += o.pd_nc;
        self.pc_nc += o.pc_nc;
    }

    fn quiet(&self) -> bool {
        self.open == 0 && self.pd == 0 && self.pc == 0 && self.pd_nc == 0 && self.pc_nc == 0
    }
}

#[derive(Clone, Debug, Default)]
pub struct Snap {
    pub accts: BTreeMap<String, Acc>,
    pub names: BTreeMap<String, String>,
}

impl Snap {
    fn sum(&self, prefixes: &[&str]) -> Acc {
        let mut t = Acc::default();
        for (code, a) in &self.accts {
            if prefixes.iter().any(|p| code.starts_with(p)) {
                t.add(a);
            }
        }
        t
    }

    fn active(&self, prefix: &str) -> Vec<String> {
        self.accts
            .iter()
            .filter(|(c, a)| c.starts_with(prefix) && !a.quiet())
            .map(|(c, _)| c.clone())
            .collect()
    }

    fn name(&self, code: &str) -> String {
        self.names.get(code).cloned().unwrap_or_default()
    }
}

#[derive(Clone, Debug)]
pub struct ObjBal {
    pub account: String,
    pub code: String,
    pub name: String,
    pub open: i64,
    pub close: i64,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct Col {
    pub key: &'static str,
    pub label: &'static str,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct NoteRow {
    pub label: String,
    pub account: String,
    pub kind: &'static str,
    pub cells: Vec<Option<i64>>,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct NoteTable {
    pub id: &'static str,
    pub title: &'static str,
    pub hint: &'static str,
    pub columns: Vec<Col>,
    pub rows: Vec<NoteRow>,
}

#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct NotesForm {
    pub from: String,
    pub to: String,
    pub tables: Vec<NoteTable>,
    pub warnings: Vec<String>,
    pub review: String,
}

impl NotesForm {
    pub fn cell(&self, table: &str, row: &str, col: usize) -> Option<i64> {
        self.tables
            .iter()
            .find(|t| t.id == table)?
            .rows
            .iter()
            .find(|r| r.label == row || r.account == row)?
            .cells
            .get(col)
            .copied()
            .flatten()
    }
}

#[derive(Clone, Copy)]
enum Nat {
    D,
    C,
}

fn natural(nat: Nat, net: i64) -> i64 {
    match nat {
        Nat::D => net,
        Nat::C => -net,
    }
}

fn flow(nat: Nat, a: &Acc) -> i64 {
    match nat {
        Nat::D => a.pd_nc - a.pc_nc,
        Nat::C => a.pc_nc - a.pd_nc,
    }
}

const BALANCE: [Col; 2] = [
    Col {
        key: "end",
        label: "Số cuối kỳ",
    },
    Col {
        key: "begin",
        label: "Số đầu kỳ",
    },
];

const FLOW: [Col; 2] = [
    Col {
        key: "cur",
        label: "Kỳ này",
    },
    Col {
        key: "prior",
        label: "Cùng kỳ năm trước",
    },
];

fn movement(inc: &'static str, dec: &'static str) -> Vec<Col> {
    vec![
        Col {
            key: "begin",
            label: "Số đầu kỳ",
        },
        Col {
            key: "inc",
            label: inc,
        },
        Col {
            key: "dec",
            label: dec,
        },
        Col {
            key: "end",
            label: "Số cuối kỳ",
        },
    ]
}

struct Tb {
    id: &'static str,
    title: &'static str,
    hint: &'static str,
    columns: Vec<Col>,
    rows: Vec<NoteRow>,
    start: usize,
}

impl Tb {
    fn new(id: &'static str, title: &'static str, hint: &'static str, columns: &[Col]) -> Self {
        Self {
            id,
            title,
            hint,
            columns: columns.to_vec(),
            rows: Vec::new(),
            start: 0,
        }
    }

    fn push(&mut self, kind: &'static str, label: &str, account: &str, cells: Vec<Option<i64>>) {
        self.rows.push(NoteRow {
            label: label.to_owned(),
            account: account.to_owned(),
            kind,
            cells,
        });
    }

    fn heading(&mut self, label: &str) {
        self.push("heading", label, "", vec![None; self.columns.len()]);
        self.start = self.rows.len();
    }

    fn line(&mut self, label: &str, account: &str, cells: Vec<i64>) {
        self.push(
            "line",
            label,
            account,
            cells.into_iter().map(Some).collect(),
        );
    }

    fn memo(&mut self, label: &str, account: &str, cells: Vec<Option<i64>>) {
        self.push("memo", label, account, cells);
    }

    fn sum_of(&self, rows: &[NoteRow]) -> Vec<i64> {
        (0..self.columns.len())
            .map(|c| {
                rows.iter()
                    .filter(|r| r.kind == "line")
                    .filter_map(|r| r.cells.get(c).copied().flatten())
                    .sum()
            })
            .collect()
    }

    fn total(&mut self, label: &str) -> Vec<i64> {
        let sums = self.sum_of(&self.rows[self.start..]);
        self.push("total", label, "", sums.iter().copied().map(Some).collect());
        self.start = self.rows.len();
        sums
    }

    fn finish(self) -> NoteTable {
        NoteTable {
            id: self.id,
            title: self.title,
            hint: self.hint,
            columns: self.columns,
            rows: self.rows,
        }
    }
}

fn bal_cells(a: &Acc, nat: Nat, sign: i64) -> Vec<i64> {
    vec![
        sign * natural(nat, a.open + a.pd - a.pc),
        sign * natural(nat, a.open),
    ]
}

fn mv_cells(a: &Acc, nat: Nat, sign: i64) -> Vec<i64> {
    let (inc, dec) = match nat {
        Nat::D => (a.pd, a.pc),
        Nat::C => (a.pc, a.pd),
    };
    vec![
        sign * natural(nat, a.open),
        sign * inc,
        sign * dec,
        sign * natural(nat, a.open + a.pd - a.pc),
    ]
}

fn balance_table(
    id: &'static str,
    title: &'static str,
    hint: &'static str,
    defs: &[(&str, &[&str], Nat, i64)],
    cur: &Snap,
    total: &str,
) -> NoteTable {
    let mut t = Tb::new(id, title, hint, &BALANCE);
    for (label, prefixes, nat, sign) in defs {
        t.line(
            label,
            &prefixes.join(", "),
            bal_cells(&cur.sum(prefixes), *nat, *sign),
        );
    }
    t.total(total);
    t.finish()
}

fn flow_block(t: &mut Tb, prefix: &str, nat: Nat, sign: i64, cur: &Snap, prior: &Snap) {
    let mut codes = cur.active(prefix);
    for c in prior.active(prefix) {
        if !codes.contains(&c) {
            codes.push(c);
        }
    }
    codes.sort();
    for code in codes {
        let a = cur.accts.get(&code).cloned().unwrap_or_default();
        let b = prior.accts.get(&code).cloned().unwrap_or_default();
        let (x, y) = (sign * flow(nat, &a), sign * flow(nat, &b));
        if x == 0 && y == 0 {
            continue;
        }
        let name = if cur.names.contains_key(&code) {
            cur.name(&code)
        } else {
            prior.name(&code)
        };
        t.line(&name, &code, vec![x, y]);
    }
}

fn mv_block(t: &mut Tb, prefix: &str, nat: Nat, sign: i64, cur: &Snap) {
    for code in cur.active(prefix) {
        let a = cur.accts.get(&code).cloned().unwrap_or_default();
        t.line(&cur.name(&code), &code, mv_cells(&a, nat, sign));
    }
}

pub fn shift_back(d: Date) -> Date {
    year_before_end(d)
}

#[allow(clippy::too_many_lines)]
pub fn build_form(from: Date, to: Date, cur: &Snap, prior: &Snap, objs: &[ObjBal]) -> NotesForm {
    use Nat::{C, D};
    let mut tables: Vec<NoteTable> = Vec::new();

    tables.push(balance_table(
        "N01",
        "Tiền",
        "Tiền mặt, tiền gửi ngân hàng, tiền đang chuyển. Các khoản tương đương tiền (kỳ hạn gốc không quá 3 tháng) nằm trong 128: chưa tách.",
        &[
            ("Tiền mặt", &["111"], D, 1),
            ("Tiền gửi ngân hàng", &["112"], D, 1),
            ("Tiền đang chuyển", &["113"], D, 1),
        ],
        cur,
        "Cộng",
    ));
    tables.push(balance_table(
        "N02",
        "Các khoản đầu tư tài chính",
        "Giá gốc theo sổ cái; dự phòng là số âm. Chưa phân loại ngắn hạn, dài hạn và chưa có giá trị hợp lý.",
        &[
            ("Chứng khoán kinh doanh", &["121"], D, 1),
            ("Đầu tư nắm giữ đến ngày đáo hạn", &["128"], D, 1),
            ("Đầu tư vào công ty con", &["221"], D, 1),
            ("Đầu tư vào công ty liên doanh, liên kết", &["222"], D, 1),
            ("Đầu tư góp vốn vào đơn vị khác và đầu tư khác", &["228"], D, 1),
            ("Dự phòng giảm giá chứng khoán kinh doanh", &["2291"], C, -1),
            ("Dự phòng tổn thất đầu tư vào đơn vị khác", &["2292"], C, -1),
        ],
        cur,
        "Cộng",
    ));

    for (id, title, account, positive_is_debit, total, memo_label, hint) in [
        (
            "N03",
            "Phải thu của khách hàng",
            "131",
            true,
            "Cộng phải thu của khách hàng",
            "Người mua trả tiền trước (số dư Có của 131)",
            "Mỗi khách hàng một dòng, chỉ số dư Nợ; số dư Có hiện ở dòng người mua trả tiền trước.",
        ),
        (
            "N10",
            "Phải trả người bán",
            "331",
            false,
            "Cộng phải trả người bán",
            "Trả trước cho người bán (số dư Nợ của 331)",
            "Mỗi nhà cung cấp một dòng, chỉ số dư Có; số dư Nợ hiện ở dòng trả trước cho người bán.",
        ),
    ] {
        let mut t = Tb::new(id, title, hint, &BALANCE);
        let nat = |v: i64| if positive_is_debit { v } else { -v };
        let (mut adv_end, mut adv_begin) = (0, 0);
        let acct = cur.sum(&[account]);
        let mut rows: Vec<(String, i64, i64)> = objs
            .iter()
            .filter(|o| o.account == account)
            .map(|o| (format!("{} — {}", o.code, o.name), o.close, o.open))
            .collect();
        let (obj_end, obj_begin) = (
            rows.iter().map(|r| r.1).sum::<i64>(),
            rows.iter().map(|r| r.2).sum::<i64>(),
        );
        let (rest_end, rest_begin) = (
            acct.open + acct.pd - acct.pc - obj_end,
            acct.open - obj_begin,
        );
        if rest_end != 0 || rest_begin != 0 {
            rows.push(("Không gắn đối tượng".to_owned(), rest_end, rest_begin));
        }
        for (label, close, open) in rows {
            let (end, begin) = (nat(close), nat(open));
            adv_end += (-end).max(0);
            adv_begin += (-begin).max(0);
            if end.max(0) != 0 || begin.max(0) != 0 {
                t.line(&label, account, vec![end.max(0), begin.max(0)]);
            }
        }
        t.total(total);
        t.memo(memo_label, account, vec![Some(adv_end), Some(adv_begin)]);
        tables.push(t.finish());
    }

    tables.push(balance_table(
        "N04",
        "Phải thu khác, tạm ứng và ký quỹ",
        "Phải thu nội bộ, phải thu khác, tạm ứng, ký quỹ; dự phòng phải thu khó đòi là số âm.",
        &[
            ("Phải thu nội bộ", &["136"], D, 1),
            ("Phải thu khác", &["138"], D, 1),
            ("Tạm ứng", &["141"], D, 1),
            ("Ký quỹ, ký cược", &["244"], D, 1),
            ("Dự phòng phải thu khó đòi", &["2293"], C, -1),
        ],
        cur,
        "Cộng",
    ));
    tables.push(balance_table(
        "N05",
        "Hàng tồn kho",
        "Giá gốc theo sổ cái; dự phòng giảm giá hàng tồn kho là số âm.",
        &[
            ("Hàng mua đang đi đường", &["151"], D, 1),
            ("Nguyên liệu, vật liệu", &["152"], D, 1),
            ("Công cụ, dụng cụ", &["153"], D, 1),
            ("Chi phí sản xuất, kinh doanh dở dang", &["154"], D, 1),
            ("Thành phẩm", &["155"], D, 1),
            ("Hàng hóa", &["156"], D, 1),
            ("Hàng gửi đi bán", &["157"], D, 1),
            ("Hàng hóa kho bảo thuế", &["158"], D, 1),
            ("Dự phòng giảm giá hàng tồn kho", &["2294"], C, -1),
        ],
        cur,
        "Cộng giá trị hàng tồn kho",
    ));

    {
        let mut t = Tb::new(
            "N06",
            "Tăng, giảm tài sản cố định hữu hình",
            "Nguyên giá theo từng tài khoản con của 211; tăng là phát sinh Nợ, giảm là phát sinh Có (kể cả thanh lý). Hao mòn lũy kế 2141: tăng là khấu hao trong kỳ.",
            &movement("Tăng trong kỳ", "Giảm trong kỳ"),
        );
        t.heading("Nguyên giá");
        mv_block(&mut t, "211", D, 1, cur);
        let cost = t.total("Cộng nguyên giá");
        let dep = mv_cells(&cur.sum(&["2141"]), C, 1);
        t.heading("Hao mòn lũy kế");
        t.line(
            "Hao mòn lũy kế tài sản cố định hữu hình",
            "2141",
            dep.clone(),
        );
        t.memo(
            "Giá trị còn lại",
            "",
            vec![Some(cost[0] - dep[0]), None, None, Some(cost[3] - dep[3])],
        );
        tables.push(t.finish());
    }

    {
        let mut t = Tb::new(
            "N07",
            "Tài sản cố định thuê tài chính, vô hình, bất động sản đầu tư và xây dựng cơ bản dở dang",
            "Nguyên giá và hao mòn lũy kế của từng nhóm; xây dựng cơ bản dở dang 241 theo tài khoản con (tăng là chi phí phát sinh, giảm là kết chuyển).",
            &movement("Tăng trong kỳ", "Giảm trong kỳ"),
        );
        t.heading("Nguyên giá");
        for (label, p) in [
            ("Tài sản cố định thuê tài chính", "212"),
            ("Tài sản cố định vô hình", "213"),
            ("Bất động sản đầu tư", "217"),
        ] {
            t.line(label, p, mv_cells(&cur.sum(&[p]), D, 1));
        }
        t.total("Cộng nguyên giá");
        t.heading("Hao mòn lũy kế");
        for (label, p) in [
            ("Hao mòn tài sản cố định thuê tài chính", "2142"),
            ("Hao mòn tài sản cố định vô hình", "2143"),
            ("Hao mòn bất động sản đầu tư", "2147"),
        ] {
            t.line(label, p, mv_cells(&cur.sum(&[p]), C, 1));
        }
        t.total("Cộng hao mòn lũy kế");
        t.heading("Xây dựng cơ bản dở dang");
        mv_block(&mut t, "241", D, 1, cur);
        t.total("Cộng xây dựng cơ bản dở dang");
        tables.push(t.finish());
    }

    tables.push(balance_table(
        "N08",
        "Chi phí trả trước, tài sản thuế và thuế GTGT được khấu trừ",
        "Chi phí trả trước chưa tách ngắn hạn và dài hạn.",
        &[
            ("Chi phí trả trước", &["242"], D, 1),
            ("Tài sản thuế thu nhập hoãn lại", &["243"], D, 1),
            ("Thuế giá trị gia tăng được khấu trừ", &["133"], D, 1),
        ],
        cur,
        "Cộng",
    ));

    {
        let mut t = Tb::new(
            "N09",
            "Vay, nợ thuê tài chính và trái phiếu",
            "Tăng là phát sinh Có (vay thêm), giảm là phát sinh Nợ (trả nợ gốc). Chưa tách ngắn hạn, dài hạn và nợ đến hạn.",
            &movement("Vay thêm trong kỳ", "Trả nợ gốc trong kỳ"),
        );
        for (label, p) in [
            ("Vay", "3411"),
            ("Nợ thuê tài chính", "3412"),
            ("Trái phiếu phát hành", "343"),
            ("Nhận ký quỹ, ký cược", "344"),
        ] {
            t.line(label, p, mv_cells(&cur.sum(&[p]), C, 1));
        }
        t.total("Cộng");
        tables.push(t.finish());
    }

    {
        let mut t = Tb::new(
            "N11",
            "Thuế và các khoản phải nộp Nhà nước",
            "Phải nộp là phát sinh Có, đã nộp là phát sinh Nợ (kể cả bù trừ thuế GTGT đầu vào). Số dư Nợ (nộp thừa) hiện số âm.",
            &movement("Số phải nộp trong kỳ", "Số đã nộp trong kỳ"),
        );
        for (label, p) in [
            ("Thuế giá trị gia tăng", "3331"),
            ("Thuế tiêu thụ đặc biệt", "3332"),
            ("Thuế xuất, nhập khẩu", "3333"),
            ("Thuế thu nhập doanh nghiệp", "3334"),
            ("Thuế thu nhập cá nhân", "3335"),
            ("Thuế tài nguyên", "3336"),
            ("Thuế nhà đất, tiền thuê đất", "3337"),
            ("Thuế bảo vệ môi trường và các loại thuế khác", "3338"),
            ("Phí, lệ phí và các khoản phải nộp khác", "3339"),
        ] {
            t.line(label, p, mv_cells(&cur.sum(&[p]), C, 1));
        }
        t.total("Cộng");
        tables.push(t.finish());
    }

    {
        let mut t = Tb::new(
            "N12",
            "Phải trả người lao động, chi phí phải trả và phải trả khác",
            "Phải trả khác (338) chi tiết theo tài khoản con có số dư hoặc phát sinh (bảo hiểm, kinh phí công đoàn...).",
            &BALANCE,
        );
        for (label, p) in [
            ("Phải trả người lao động", "334"),
            ("Chi phí phải trả", "335"),
            ("Phải trả nội bộ", "336"),
        ] {
            t.line(label, p, bal_cells(&cur.sum(&[p]), C, 1));
        }
        for code in cur.active("338") {
            let a = cur.accts.get(&code).cloned().unwrap_or_default();
            t.line(&cur.name(&code), &code, bal_cells(&a, C, 1));
        }
        t.total("Cộng");
        tables.push(t.finish());
    }

    {
        let mut t = Tb::new(
            "N13",
            "Biến động vốn chủ sở hữu",
            "Lợi nhuận sau thuế chưa phân phối (421) tính cả lãi, lỗ của các tài khoản loại 5-9 chưa kết chuyển; cổ phiếu quỹ (419) là số âm.",
            &movement("Tăng trong kỳ", "Giảm trong kỳ"),
        );
        for (label, p, nat, sign) in [
            ("Vốn góp của chủ sở hữu", "4111", C, 1),
            ("Thặng dư vốn cổ phần", "4112", C, 1),
            ("Quyền chọn chuyển đổi trái phiếu", "4113", C, 1),
            ("Vốn khác của chủ sở hữu", "4118", C, 1),
            ("Cổ phiếu quỹ", "419", D, -1),
            ("Chênh lệch đánh giá lại tài sản", "412", C, 1),
            ("Chênh lệch tỷ giá hối đoái", "413", C, 1),
            ("Quỹ đầu tư phát triển", "414", C, 1),
            ("Quỹ khác thuộc vốn chủ sở hữu", "418", C, 1),
        ] {
            t.line(label, p, mv_cells(&cur.sum(&[p]), nat, sign));
        }
        let a421 = cur.sum(&["421"]);
        let pl = cur.sum(&["5", "6", "7", "8", "9"]);
        let profit = pl.pc_nc - pl.pd_nc;
        let begin = -a421.open - pl.open;
        let inc = profit + a421.pc_nc;
        let dec = a421.pd_nc;
        t.line(
            "Lợi nhuận sau thuế chưa phân phối",
            "421",
            vec![begin, inc, dec, begin + inc - dec],
        );
        t.total("Cộng vốn chủ sở hữu");
        t.memo(
            "Trong đó: lợi nhuận (lỗ) sau thuế của kỳ này",
            "5-9",
            vec![None, Some(profit), None, None],
        );
        tables.push(t.finish());
    }

    {
        let mut t = Tb::new(
            "N14",
            "Doanh thu bán hàng và cung cấp dịch vụ",
            "Phát sinh Có trừ Nợ của 511 theo tài khoản con (không kể kết chuyển); các khoản giảm trừ doanh thu (521) là số âm.",
            &FLOW,
        );
        flow_block(&mut t, "511", C, 1, cur, prior);
        let gross = t.total("Cộng doanh thu bán hàng và cung cấp dịch vụ");
        let ded = [-flow(D, &cur.sum(&["521"])), -flow(D, &prior.sum(&["521"]))];
        t.line("Các khoản giảm trừ doanh thu", "521", ded.to_vec());
        t.push(
            "total",
            "Doanh thu thuần",
            "",
            vec![Some(gross[0] + ded[0]), Some(gross[1] + ded[1])],
        );
        tables.push(t.finish());
    }
    for (id, title, hint, prefix, nat, total) in [
        (
            "N15",
            "Giá vốn hàng bán",
            "Phát sinh Nợ trừ Có của 632 theo tài khoản con (không kể kết chuyển).",
            "632",
            D,
            "Cộng giá vốn hàng bán",
        ),
        (
            "N16",
            "Doanh thu hoạt động tài chính",
            "Phát sinh Có trừ Nợ của 515 theo tài khoản con (không kể kết chuyển).",
            "515",
            C,
            "Cộng doanh thu hoạt động tài chính",
        ),
        (
            "N17",
            "Chi phí tài chính",
            "Phát sinh Nợ trừ Có của 635 theo tài khoản con (không kể kết chuyển).",
            "635",
            D,
            "Cộng chi phí tài chính",
        ),
    ] {
        let mut t = Tb::new(id, title, hint, &FLOW);
        flow_block(&mut t, prefix, nat, 1, cur, prior);
        t.total(total);
        tables.push(t.finish());
    }
    {
        let mut t = Tb::new(
            "N18",
            "Chi phí bán hàng và chi phí quản lý doanh nghiệp",
            "Phát sinh Nợ trừ Có của 641 và 642 theo tài khoản con (không kể kết chuyển). Chưa có bảng chi phí theo yếu tố.",
            &FLOW,
        );
        t.heading("Chi phí bán hàng");
        flow_block(&mut t, "641", D, 1, cur, prior);
        t.total("Cộng chi phí bán hàng");
        t.heading("Chi phí quản lý doanh nghiệp");
        flow_block(&mut t, "642", D, 1, cur, prior);
        t.total("Cộng chi phí quản lý doanh nghiệp");
        tables.push(t.finish());
    }
    {
        let mut t = Tb::new(
            "N19",
            "Thu nhập khác, chi phí khác và chi phí thuế thu nhập doanh nghiệp",
            "Thu nhập khác (711), chi phí khác (811) và chi phí thuế TNDN (821) theo tài khoản con (không kể kết chuyển).",
            &FLOW,
        );
        t.heading("Thu nhập khác");
        flow_block(&mut t, "711", C, 1, cur, prior);
        t.total("Cộng thu nhập khác");
        t.heading("Chi phí khác");
        flow_block(&mut t, "811", D, 1, cur, prior);
        t.total("Cộng chi phí khác");
        t.heading("Chi phí thuế thu nhập doanh nghiệp");
        flow_block(&mut t, "821", D, 1, cur, prior);
        t.total("Cộng chi phí thuế thu nhập doanh nghiệp");
        tables.push(t.finish());
    }

    let mut warnings = Vec::new();
    if (to - from).whole_days() > 366 {
        warnings.push(
            "Kỳ báo cáo dài hơn một năm: cột \"Cùng kỳ năm trước\" là cùng khoảng ngày lùi đúng một năm.".to_owned(),
        );
    }
    if cur.accts.is_empty() {
        warnings.push("Sổ cái chưa có số liệu trong kỳ này.".to_owned());
    }
    NotesForm {
        from: format_date(from),
        to: format_date(to),
        tables,
        warnings,
        review: crate::review::text(crate::review::NOTES_B09).to_owned(),
    }
}

pub async fn snapshot<R: LedgerRead>(
    ledger: &R,
    from: Date,
    to: Date,
    report_to: Date,
) -> Result<Snap, AppError> {
    let mut snap = Snap::default();
    for (code, name) in ledger.account_names().await? {
        snap.names.insert(code, name);
    }
    for m in ledger.note_movements(from, to).await? {
        snap.accts.insert(
            m.code,
            Acc {
                open: m.open_net,
                pd: m.debit,
                pc: m.credit,
                pd_nc: m.debit_without_closing,
                pc_nc: m.credit_without_closing,
            },
        );
    }
    let effects = effects_by(ledger, report_to).await?;
    let settings = ledger.report_settings().await?;
    if let Some(before) = from.previous_day() {
        for s in balance_sides(&effects, before, settings.fy_start_month) {
            snap.accts.entry(s.code.to_owned()).or_default().open += s.debit - s.credit;
        }
    }
    let mut flow = |code: &str, debit: i64, credit: i64| {
        let a = snap.accts.entry(code.to_owned()).or_default();
        a.pd += debit;
        a.pc += credit;
        a.pd_nc += debit;
        a.pc_nc += credit;
    };
    for s in turnover_sides(&effects, from, to) {
        flow(s.code, s.debit, s.credit);
    }
    if from < settings.books_start_date {
        for f in ledger.comparative_figures("TK", from, to).await? {
            if credit_natured(&f.code) {
                flow(&f.code, 0, f.amount);
            } else {
                flow(&f.code, f.amount, 0);
            }
        }
    }
    Ok(snap)
}

pub async fn object_balances<R: LedgerRead>(
    ledger: &R,
    from: Date,
    to: Date,
) -> Result<Vec<ObjBal>, AppError> {
    let mut out: Vec<ObjBal> = ledger
        .partner_balances(from, to)
        .await?
        .into_iter()
        .map(|b| ObjBal {
            account: b.account,
            code: b.object_code,
            name: b.object_name,
            open: b.open,
            close: b.close,
        })
        .collect();
    let effects = effects_by(ledger, to).await?;
    let month = ledger.report_settings().await?.fy_start_month;
    for (day, opening) in [(from.previous_day(), true), (Some(to), false)] {
        let Some(day) = day else { continue };
        for s in balance_sides(&effects, day, month) {
            let Some(o) = s.object else { continue };
            let account = s.code.get(..3).unwrap_or(s.code);
            if account != "131" && account != "331" {
                continue;
            }
            let net = s.debit - s.credit;
            let i = out
                .iter()
                .position(|b| b.account == account && b.code == o.code)
                .unwrap_or_else(|| {
                    out.push(ObjBal {
                        account: account.to_owned(),
                        code: o.code.clone(),
                        name: o.name.clone(),
                        open: 0,
                        close: 0,
                    });
                    out.len() - 1
                });
            if opening {
                out[i].open += net;
            } else {
                out[i].close += net;
            }
        }
    }
    Ok(out)
}

pub async fn build<R: LedgerRead>(ledger: &R, from: Date, to: Date) -> Result<NotesForm, AppError> {
    if from > to {
        return Err(AppError::bad_request(
            "invalid_input",
            "Ngày bắt đầu phải trước ngày kết thúc.",
        ));
    }
    let cur = snapshot(ledger, from, to, to).await?;
    let prior = snapshot(ledger, year_before(from), shift_back(to), to).await?;
    let objs = object_balances(ledger, from, to).await?;
    Ok(build_form(from, to, &cur, &prior, &objs))
}
