use crate::notes::{Col, NoteRow, NoteTable};
use time::Date;
use vab_app::AppError;
use vab_app::ledger_read::LedgerRead;

type Turnover = Vec<(String, Option<String>, i64, i64)>;

async fn turnover<R: LedgerRead>(ledger: &R, from: Date, to: Date) -> Result<Turnover, AppError> {
    const PREFIXES: [&str; 5] = ["411", "419", "421", "343", "3388"];
    Ok(ledger
        .code_turnover(from, to)
        .await?
        .into_iter()
        .filter(|t| PREFIXES.iter().any(|p| t.code.starts_with(p)))
        .map(|t| (t.code, t.contra, t.debit, t.credit))
        .collect())
}

struct Row_ {
    label: &'static str,
    account: &'static str,
    kind: &'static str,
    debit: bool,
    prefix: &'static str,
    only: &'static [&'static str],
    exclude: &'static [&'static str],
}

fn amount(t: &Turnover, r: &Row_) -> i64 {
    let hit = |x: &Option<String>, list: &[&str]| {
        x.as_ref()
            .is_some_and(|c| list.iter().any(|p| c.starts_with(p)))
    };
    t.iter()
        .filter(|(c, contra, _, _)| {
            c.starts_with(r.prefix)
                && !hit(contra, r.exclude)
                && (r.only.is_empty() || hit(contra, r.only))
        })
        .map(|(_, _, d, cr)| if r.debit { *d } else { *cr })
        .sum()
}

fn cols() -> Vec<Col> {
    vec![
        Col {
            key: "period",
            label: "Trong kỳ",
        },
        Col {
            key: "ytd",
            label: "Lũy kế từ đầu năm",
        },
    ]
}

fn heading(label: &'static str) -> Row_ {
    Row_ {
        label,
        account: "",
        kind: "heading",
        debit: false,
        prefix: "",
        only: &[],
        exclude: &[],
    }
}

fn build_table(
    id: &'static str,
    title: &'static str,
    hint: &'static str,
    specs: &[Row_],
    period: &Turnover,
    ytd: &Turnover,
) -> NoteTable {
    let rows = specs
        .iter()
        .map(|s| NoteRow {
            label: s.label.to_owned(),
            account: s.account.to_owned(),
            kind: s.kind,
            cells: if s.kind == "heading" {
                vec![None, None]
            } else {
                vec![Some(amount(period, s)), Some(amount(ytd, s))]
            },
        })
        .collect();
    NoteTable {
        id,
        title,
        hint,
        columns: cols(),
        rows,
    }
}

pub async fn securities_tables<R: LedgerRead>(
    ledger: &R,
    year_start: Date,
    from: Date,
    to: Date,
) -> Result<Vec<NoteTable>, AppError> {
    let period = turnover(ledger, from, to).await?;
    let ytd = turnover(ledger, year_start, to).await?;
    let issue = [
        heading("Chứng khoán vốn"),
        Row_ {
            label: "Phát hành cổ phiếu, góp thêm vốn (trừ cổ tức bằng cổ phiếu và chuyển đổi trái phiếu)",
            account: "Có 4111",
            kind: "line",
            debit: false,
            prefix: "4111",
            only: &[],
            exclude: &["421", "343"],
        },
        Row_ {
            label: "trong đó: cổ phiếu ưu đãi",
            account: "Có 41112",
            kind: "memo",
            debit: false,
            prefix: "41112",
            only: &[],
            exclude: &["421", "343"],
        },
        Row_ {
            label: "Phát hành cổ phiếu để trả cổ tức",
            account: "Có 4111, đối ứng 421",
            kind: "line",
            debit: false,
            prefix: "4111",
            only: &["421"],
            exclude: &[],
        },
        Row_ {
            label: "Phát hành cổ phiếu do chuyển đổi trái phiếu",
            account: "Có 4111, đối ứng 343",
            kind: "line",
            debit: false,
            prefix: "4111",
            only: &["343"],
            exclude: &[],
        },
        Row_ {
            label: "Thặng dư vốn tăng (phát hành trên mệnh giá)",
            account: "Có 4112",
            kind: "line",
            debit: false,
            prefix: "4112",
            only: &[],
            exclude: &[],
        },
        Row_ {
            label: "Mua lại cổ phiếu của chính mình",
            account: "Nợ 419",
            kind: "line",
            debit: true,
            prefix: "419",
            only: &[],
            exclude: &[],
        },
        Row_ {
            label: "Bán lại, tái phát hành cổ phiếu đã mua lại",
            account: "Có 419",
            kind: "line",
            debit: false,
            prefix: "419",
            only: &[],
            exclude: &[],
        },
        Row_ {
            label: "Giảm vốn góp, hoàn trả vốn cho chủ sở hữu",
            account: "Nợ 4111",
            kind: "line",
            debit: true,
            prefix: "4111",
            only: &[],
            exclude: &[],
        },
        heading("Chứng khoán nợ (trái phiếu)"),
        Row_ {
            label: "Phát hành trái phiếu",
            account: "Có 343",
            kind: "line",
            debit: false,
            prefix: "343",
            only: &[],
            exclude: &[],
        },
        Row_ {
            label: "Hoàn trả trái phiếu (trừ phần chuyển thành cổ phiếu)",
            account: "Nợ 343",
            kind: "line",
            debit: true,
            prefix: "343",
            only: &[],
            exclude: &["411"],
        },
        Row_ {
            label: "Chuyển trái phiếu thành cổ phiếu",
            account: "Nợ 343, đối ứng 411",
            kind: "line",
            debit: true,
            prefix: "343",
            only: &["411"],
            exclude: &[],
        },
    ];
    let dividends = [
        heading("Cổ tức, lợi nhuận chia cho chủ sở hữu"),
        Row_ {
            label: "Cổ tức, lợi nhuận được chia bằng tiền hoặc ghi nhận phải trả",
            account: "Nợ 421, đối ứng 3388, 111, 112",
            kind: "line",
            debit: true,
            prefix: "421",
            only: &["3388", "111", "112"],
            exclude: &[],
        },
        Row_ {
            label: "Cổ tức bằng cổ phiếu",
            account: "Nợ 421, đối ứng 4111, 4112",
            kind: "line",
            debit: true,
            prefix: "421",
            only: &["4111", "4112"],
            exclude: &[],
        },
        Row_ {
            label: "Đã chi trả bằng tiền từ TK 3388 (có thể gồm cả khoản phải trả khác, không phải cổ tức)",
            account: "Nợ 3388, đối ứng 111, 112",
            kind: "memo",
            debit: true,
            prefix: "3388",
            only: &["111", "112"],
            exclude: &[],
        },
    ];
    Ok(vec![
        build_table(
            "VI.5",
            "Phát hành, mua lại và hoàn trả chứng khoán nợ và chứng khoán vốn (số tiền theo sổ cái)",
            "Phát sinh các tài khoản 411, 419, 343 phân loại theo tài khoản đối ứng; dòng trống là không phát sinh. Chưa có số lượng cổ phiếu, giá phát hành, chiết khấu hay phụ trội trái phiếu: soạn bằng chữ. DRAFT.",
            &issue,
            &period,
            &ytd,
        ),
        build_table(
            "VI.6",
            "Cổ tức, lợi nhuận đã chia (số tiền theo sổ cái)",
            "Phát sinh Nợ TK 421 theo tài khoản đối ứng (trích lập các quỹ không tính). Cổ tức trên mỗi cổ phần và theo loại cổ phiếu sổ cái không có: soạn bằng chữ. Dòng \"Đã chi trả\" lấy từ TK 3388 nên có thể gồm cả khoản phải trả khác. DRAFT.",
            &dividends,
            &period,
            &ytd,
        ),
    ])
}
