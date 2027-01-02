use super::*;
use crate::Catalog;

fn mau_cua_goi() -> Vec<(&'static str, &'static MauChuan, Vec<Dong>)> {
    let goi = [
        Catalog::tt99().unwrap(),
        Catalog::tt133().unwrap(),
        Catalog::tt58().unwrap(),
    ];
    assert_eq!(tat_ca().len(), TEP.len(), "có tệp mẫu chuẩn không đọc được");
    TEP.iter()
        .zip(tat_ca())
        .filter(|(_, m)| m.goi != TO_KHAI)
        .map(|((tep, _), m)| {
            let c = goi.iter().find(|c| c.regime == m.goi).expect("gói");
            let s = c.statement(&m.bao_cao).expect("báo cáo");
            let dong = s.indicators.iter().map(Dong::cua_goi).collect();
            (*tep, m, dong)
        })
        .collect()
}

fn lay(tep: &str) -> (&'static MauChuan, Vec<Dong>) {
    let (_, m, d) = mau_cua_goi()
        .into_iter()
        .find(|(t, _, _)| *t == tep)
        .expect("tệp mẫu chuẩn");
    (m, d)
}

fn noi(l: &[Lech]) -> String {
    l.iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join("\n  ")
}

#[test]
fn mau_chuan_doc_du_va_ghi_du_nguon() {
    for (tep, t) in TEP {
        let m: MauChuan = serde_json::from_str(t).unwrap_or_else(|e| panic!("{tep}: {e}"));
        assert!(
            m.nguon.len() >= 2 && !m.van_ban.is_empty() && m.ngay_doi_chieu.len() == 10,
            "{tep}"
        );
        for n in &m.nguon {
            assert!(
                n.dia_chi.contains(&n.don_vi) && n.ngay_lay.len() == 10,
                "{tep}: {}",
                n.dia_chi
            );
            let ma: BTreeSet<&str> = n.chi_tieu.iter().map(|c| c.0.as_str()).collect();
            assert_eq!(ma.len(), n.chi_tieu.len(), "{tep}: {} trùng mã", n.don_vi);
        }
        for g in m.ngoai_le.iter().chain(&m.lech_da_biet) {
            assert!(!g.ma.is_empty() && g.ly_do.len() > 20, "{tep}: {:?}", g.ma);
        }
    }
}

#[test]
fn mau_chuan_goi_quy_tac_khop_tung_ma() {
    let mut loi = Vec::new();
    for (tep, m, dong) in mau_cua_goi() {
        let kq = m.doi_chieu(&dong);
        let moi: Vec<Lech> = kq
            .lech
            .iter()
            .filter(|l| !m.lech_da_biet.iter().any(|g| g.nhac(l)))
            .cloned()
            .collect();
        if !moi.is_empty() {
            loi.push(format!("{tep}:\n  {}", noi(&moi)));
        }
        for g in &m.lech_da_biet {
            for ma in &g.ma {
                if !kq.lech.iter().any(|l| l.phan == g.phan && l.ma == *ma) {
                    loi.push(format!(
                        "{tep}: mã {ma} ({:?}) đã hết lệch, xóa khỏi lech_da_biet",
                        g.phan
                    ));
                }
            }
        }
    }
    assert!(loi.is_empty(), "\n{}", loi.join("\n"));
}

#[test]
fn mau_chuan_ma_bam_dung_voi_noi_dung_hien_hanh() {
    let cu: Vec<String> = mau_cua_goi()
        .iter()
        .filter(|(_, m, d)| m.ma_bam != ma_bam(d))
        .map(|(tep, _, d)| format!("  {tep}.json: \"ma_bam\": \"{}\",", ma_bam(d)))
        .collect();
    assert!(
        cu.is_empty(),
        "nội dung mẫu đã đổi, sửa ma_bam và ngay_doi_chieu:\n{}",
        cu.join("\n")
    );
}

#[test]
fn mau_chuan_muc_cua_tung_mau() {
    for (tep, muc) in [
        ("tt99-b01-dn", Muc::KhopHaiNguon),
        ("tt99-b02-dn", Muc::KhopHaiNguon),
        ("tt99-b03-dn-truc-tiep", Muc::KhopHaiNguon),
        ("tt99-b03-dn-gian-tiep", Muc::KhopHaiNguon),
        ("tt133-b01a-dnn", Muc::KhopHaiNguon),
        ("tt133-b02-dnn", Muc::KhopHaiNguon),
        ("tt133-b03-dnn-truc-tiep", Muc::ChuaDoiChieu),
        ("tt133-b03-dnn-gian-tiep", Muc::ChuaDoiChieu),
    ] {
        let (m, dong) = lay(tep);
        let m = MauChuan {
            ma_bam: ma_bam(&dong),
            ..m.clone()
        };
        let kq = m.doi_chieu(&dong);
        assert_eq!(kq.muc, muc, "{tep}: {}", kq.cau());
        assert_eq!(kq.khop == kq.tong, muc == Muc::KhopHaiNguon, "{tep}");
    }
}

#[test]
fn mau_chuan_lam_hong_mot_ma_mot_ten_mot_cong_thuc_thi_bat_dung_ma() {
    let (m, dong) = lay("tt133-b01a-dnn");
    assert!(m.so_voi(&dong).is_empty());
    let sua = |ma: &str, f: fn(&mut Dong)| -> String {
        let mut d = dong.clone();
        f(d.iter_mut().find(|x| x.ma == ma).unwrap());
        let kq = m.doi_chieu(&d);
        assert!(kq.noi_dung_doi && kq.muc == Muc::ChuaDoiChieu);
        m.so_voi(&d)
            .iter()
            .map(|x| format!("{} {:?}", x.ma, x.phan))
            .collect::<Vec<_>>()
            .join(", ")
    };
    assert_eq!(sua("131", |d| d.ma = "139".into()), "131 Ma, 139 Ma");
    assert_eq!(
        sua("132", |d| d.ten = "Trả trước cho khách hàng".into()),
        "132 Ten"
    );
    assert_eq!(
        sua("120", |d| {
            d.cong_thuc = "[121] + [122]".into();
            d.cong = "[121] + [122]".into();
        }),
        "120 Cong"
    );
    assert_eq!(sua("110", |d| d.cong_thuc = "DuNo(111)".into()), "");
}

#[test]
fn mau_chuan_mot_nguon_hoac_hai_nguon_khac_nhau_thi_chua_dat() {
    let (m, dong) = lay("tt133-b02-dnn");
    let mut mot = m.clone();
    mot.nguon.truncate(1);
    assert_eq!(mot.doi_chieu(&dong).muc, Muc::ChuaDoiChieu);
    let mut trung = m.clone();
    trung.nguon[1].don_vi = trung.nguon[0].don_vi.clone();
    assert_eq!(trung.doi_chieu(&dong).muc, Muc::ChuaDoiChieu);
    let mut khac = m.clone();
    khac.nguon[1].chi_tieu[0].1 = "Tên khác".into();
    let ma = khac.nguon[1].chi_tieu[0].0.clone();
    assert!(khac.thieu_nguon().iter().any(|l| l.ma == ma));
    mot.nguon[0].loai = LoaiNguon::VanBanGoc;
    mot.ma_bam = ma_bam(&dong);
    assert_eq!(mot.doi_chieu(&dong).muc, Muc::KhopVanBanGoc);
}

#[test]
fn mau_chuan_chuan_hoa_ten_va_phep_cong() {
    for (a, b) in [
        ("I. Tiền", "Tiền"),
        ("A - TÀI SẢN NGẮN HẠN (100 = 110 + 120)", "Tài sản ngắn hạn"),
        ("- Giá trị hao mòn lũy kế (*)", "Giá trị hao mòn luỹ kế"),
        (
            "Tiền chi để mua sắm TSCĐ",
            "Tiền chi để mua sắm tài sản cố định",
        ),
        (
            "11. Lợi nhuận {30 = 20 - (23 + 25)}",
            "Lợi nhuận (30 = 20 - 23)",
        ),
    ] {
        assert_eq!(chuan_ten(a), chuan_ten(b));
    }
    assert_ne!(chuan_ten("Phải thu"), chuan_ten("Nợ phải thu"));
    assert_eq!(chuan_cong("20 +21 – (23 + 25)"), "+20+21-23-25");
    assert_eq!(chuan_cong("[21] + [20] - [23] - [25]"), "+20+21-23-25");
    assert_eq!(chuan_cong("C4-C5 = C8+C7"), "+C4-C5=+C7+C8");
    assert_eq!(chuan_cong("(C7 x C7a) + (C8 × C8a)"), "C7xC7a+C8xC8a");
    assert!(tuyen_tinh("DuNo(111) + DuNo(112)").is_none());
    assert!(tuyen_tinh("[01] + ").is_none() && tuyen_tinh("(01 + 02").is_none());
}

#[test]
fn mau_chuan_cau_trang_thai_ghi_su_viec() {
    let c = Catalog::tt99().unwrap();
    assert_eq!(c.doi_chieu().len(), 4);
    for p in [c, Catalog::tt133().unwrap(), Catalog::tt58().unwrap()] {
        let t = p.review_status.to_lowercase();
        assert!(t.starts_with("quy tắc tt ") && t.contains(" mã"), "{t}");
        assert!(!t.contains("draft") && !t.contains("duyệt"), "{t}");
    }
    let t = cau_to_khai("01/GTGT");
    assert!(t.contains("/30 mã") && t.contains("30/12/2026"), "{t}");
}
