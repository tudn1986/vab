use crate::IndicatorDef;
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::sync::{LazyLock, Mutex, PoisonError};

const TEP: [(&str, &str); 12] = [
    (
        "tt99-b01-dn",
        include_str!("../data/mau-chuan/tt99-b01-dn.json"),
    ),
    (
        "tt99-b02-dn",
        include_str!("../data/mau-chuan/tt99-b02-dn.json"),
    ),
    (
        "tt99-b03-dn-truc-tiep",
        include_str!("../data/mau-chuan/tt99-b03-dn-truc-tiep.json"),
    ),
    (
        "tt99-b03-dn-gian-tiep",
        include_str!("../data/mau-chuan/tt99-b03-dn-gian-tiep.json"),
    ),
    (
        "tt133-b01a-dnn",
        include_str!("../data/mau-chuan/tt133-b01a-dnn.json"),
    ),
    (
        "tt133-b02-dnn",
        include_str!("../data/mau-chuan/tt133-b02-dnn.json"),
    ),
    (
        "tt133-b03-dnn-truc-tiep",
        include_str!("../data/mau-chuan/tt133-b03-dnn-truc-tiep.json"),
    ),
    (
        "tt133-b03-dnn-gian-tiep",
        include_str!("../data/mau-chuan/tt133-b03-dnn-gian-tiep.json"),
    ),
    (
        "tt58-b01-dnsn",
        include_str!("../data/mau-chuan/tt58-b01-dnsn.json"),
    ),
    (
        "tt58-b02-dnsn",
        include_str!("../data/mau-chuan/tt58-b02-dnsn.json"),
    ),
    (
        "tt89-01-gtgt",
        include_str!("../data/mau-chuan/tt89-01-gtgt.json"),
    ),
    (
        "tt89-03-tndn",
        include_str!("../data/mau-chuan/tt89-03-tndn.json"),
    ),
];

pub const TO_KHAI: &str = "TT89";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LoaiNguon {
    VanBanGoc,
    BanCongKhai,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Nguon {
    pub don_vi: String,
    pub dia_chi: String,
    pub ngay_lay: String,
    pub loai: LoaiNguon,
    pub ma_bam_tep_goc: String,
    pub ghi_chu: String,
    pub chi_tieu: Vec<(String, String, String)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Phan {
    Ma,
    Ten,
    Cong,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GhiChu {
    pub ma: Vec<String>,
    pub phan: Phan,
    pub ly_do: String,
}

impl GhiChu {
    fn nhac(&self, l: &Lech) -> bool {
        self.phan == l.phan && self.ma.contains(&l.ma)
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MauChuan {
    pub goi: String,
    pub bao_cao: String,
    pub mau: String,
    pub van_ban: String,
    pub phu_luc: String,
    pub trang: String,
    pub ngay_van_ban: String,
    pub ngay_hieu_luc: String,
    pub ngay_doi_chieu: String,
    pub ma_bam: String,
    pub ngoai_le: Vec<GhiChu>,
    pub lech_da_biet: Vec<GhiChu>,
    pub nguon: Vec<Nguon>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dong {
    pub ma: String,
    pub ten: String,
    pub cong_thuc: String,
    pub cong: String,
}

impl Dong {
    pub fn moi(ma: &str, ten: &str, cong: &str) -> Dong {
        Dong {
            ma: ma.to_owned(),
            ten: ten.to_owned(),
            cong_thuc: cong.to_owned(),
            cong: cong.to_owned(),
        }
    }

    pub fn cua_goi(i: &IndicatorDef) -> Dong {
        let cong = if i.formula.contains('[') && tuyen_tinh(&i.formula).is_some() {
            i.formula.clone()
        } else {
            String::new()
        };
        Dong {
            ma: i.code.clone(),
            ten: i.name.clone(),
            cong_thuc: i.formula.clone(),
            cong,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lech {
    pub ma: String,
    pub phan: Phan,
    pub chi_tiet: String,
}

impl Lech {
    fn moi(ma: &str, phan: Phan, chi_tiet: String) -> Lech {
        Lech {
            ma: ma.to_owned(),
            phan,
            chi_tiet,
        }
    }
}

impl fmt::Display for Lech {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "mã {}: {}", self.ma, self.chi_tiet)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Muc {
    ChuaDoiChieu,
    KhopHaiNguon,
    KhopVanBanGoc,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KetQua {
    pub mau: String,
    pub muc: Muc,
    pub khop: usize,
    pub tong: usize,
    pub noi_dung_doi: bool,
    pub lech: Vec<Lech>,
    pub thieu_nguon: Vec<Lech>,
}

impl KetQua {
    pub fn cau(&self) -> String {
        let (mau, k, n) = (&self.mau, self.khop, self.tong);
        match self.muc {
            Muc::KhopVanBanGoc => format!("{mau} khớp văn bản gốc {k}/{n} mã"),
            Muc::KhopHaiNguon => format!("{mau} khớp hai nguồn công khai {k}/{n} mã"),
            Muc::ChuaDoiChieu if n == 0 => {
                format!("{mau} chưa đối chiếu, chưa có bảng mẫu chuẩn")
            }
            Muc::ChuaDoiChieu if self.noi_dung_doi => {
                format!("{mau} chưa đối chiếu lại từ khi nội dung mẫu đổi")
            }
            Muc::ChuaDoiChieu => {
                let cua = |p: Phan| {
                    self.lech
                        .iter()
                        .filter(move |l| l.phan == p)
                        .collect::<Vec<_>>()
                };
                let y: Vec<String> = [
                    ("sai mã", cua(Phan::Ma)),
                    ("khác tên", cua(Phan::Ten)),
                    ("khác phép cộng", cua(Phan::Cong)),
                    ("chưa đủ hai nguồn", self.thieu_nguon.iter().collect()),
                ]
                .iter()
                .filter(|(_, l)| !l.is_empty())
                .map(|(ten, l)| format!("{ten}: {}", liet_ke(l)))
                .collect();
                format!(
                    "{mau} chưa đối chiếu xong, khớp {k}/{n} mã ({})",
                    y.join("; ")
                )
            }
        }
    }
}

fn liet_ke(l: &[&Lech]) -> String {
    const TOI_DA: usize = 8;
    let ma: BTreeSet<&str> = l.iter().map(|x| x.ma.as_str()).collect();
    let dau: Vec<&str> = ma.iter().copied().take(TOI_DA).collect();
    let con = ma.len() - dau.len();
    if con == 0 {
        dau.join(", ")
    } else {
        format!("{} và {con} mã khác", dau.join(", "))
    }
}

#[derive(Default)]
struct Chuan<'a> {
    ma: BTreeSet<&'a str>,
    ten: BTreeMap<String, BTreeSet<&'a str>>,
    cong: BTreeMap<String, BTreeSet<&'a str>>,
    ten_goc: &'a str,
}

impl MauChuan {
    fn gop(&self) -> BTreeMap<&str, Chuan<'_>> {
        let mut ra: BTreeMap<&str, Chuan<'_>> = BTreeMap::new();
        for n in &self.nguon {
            let don_vi = n.don_vi.as_str();
            for (ma, ten, cong) in &n.chi_tieu {
                let c = ra.entry(ma.as_str()).or_default();
                c.ma.insert(don_vi);
                if !ten.is_empty() {
                    c.ten.entry(chuan_ten(ten)).or_default().insert(don_vi);
                    if c.ten_goc.is_empty() {
                        c.ten_goc = ten.as_str();
                    }
                }
                if !cong.is_empty() {
                    c.cong.entry(chuan_cong(cong)).or_default().insert(don_vi);
                }
            }
        }
        ra
    }

    pub fn so_voi(&self, dong: &[Dong]) -> Vec<Lech> {
        let chuan = self.gop();
        let co: BTreeMap<&str, &Dong> = dong.iter().map(|d| (d.ma.as_str(), d)).collect();
        let mut ra = Vec::new();
        for (ma, c) in &chuan {
            let Some(d) = co.get(ma) else {
                ra.push(Lech::moi(
                    ma,
                    Phan::Ma,
                    format!("thiếu, mẫu {} có \"{}\"", self.mau, c.ten_goc),
                ));
                continue;
            };
            if !c.ten.is_empty() && !c.ten.contains_key(&chuan_ten(&d.ten)) {
                ra.push(Lech::moi(
                    ma,
                    Phan::Ten,
                    format!("VAB ghi tên \"{}\", mẫu ghi \"{}\"", d.ten, c.ten_goc),
                ));
            }
            let cong = chuan_cong(&d.cong);
            let dung = if c.cong.is_empty() {
                cong.is_empty()
            } else {
                c.cong.contains_key(&cong)
            };
            if !dung {
                let doc = |s: &str| s.trim_start_matches('+').to_owned();
                let vab = if cong.is_empty() {
                    "không cộng từ các chỉ tiêu".to_owned()
                } else {
                    format!("tính {}", doc(&cong))
                };
                let mau = c.cong.keys().next().map_or_else(
                    || "mẫu không ghi phép cộng".to_owned(),
                    |k| format!("mẫu ghi {}", doc(k)),
                );
                ra.push(Lech::moi(ma, Phan::Cong, format!("VAB {vab}, {mau}")));
            }
        }
        for d in dong {
            if !chuan.contains_key(d.ma.as_str()) {
                ra.push(Lech::moi(
                    &d.ma,
                    Phan::Ma,
                    format!("thừa, mẫu {} không có mã này (\"{}\")", self.mau, d.ten),
                ));
            }
        }
        ra
    }

    pub fn thieu_nguon(&self) -> Vec<Lech> {
        let mut ra = Vec::new();
        for (ma, c) in &self.gop() {
            if c.ma.len() < 2 {
                ra.push(Lech::moi(ma, Phan::Ma, "mới có một nguồn".to_owned()));
            }
            if c.ten.is_empty() {
                ra.push(Lech::moi(
                    ma,
                    Phan::Ten,
                    "chưa nguồn nào ghi tên".to_owned(),
                ));
            }
            for (phan, ban) in [(Phan::Ten, &c.ten), (Phan::Cong, &c.cong)] {
                if !ban.is_empty() && ban.values().all(|n| n.len() < 2) {
                    let vi = if ban.len() > 1 {
                        "các nguồn ghi khác nhau"
                    } else {
                        "mới có một nguồn"
                    };
                    ra.push(Lech::moi(ma, phan, vi.to_owned()));
                }
            }
        }
        ra
    }

    fn la_ngoai_le(&self, l: &Lech) -> bool {
        self.ngoai_le.iter().any(|g| g.nhac(l))
    }

    fn khop_van_ban_goc(&self, dong: &[Dong]) -> bool {
        self.nguon
            .iter()
            .filter(|n| {
                n.loai == LoaiNguon::VanBanGoc && n.chi_tieu.iter().all(|c| !c.1.is_empty())
            })
            .any(|n| {
                let mot = MauChuan {
                    nguon: vec![n.clone()],
                    ..self.clone()
                };
                mot.so_voi(dong).iter().all(|l| self.la_ngoai_le(l))
            })
    }

    fn ket_qua(
        &self,
        muc: Muc,
        noi_dung_doi: bool,
        lech: Vec<Lech>,
        thieu_nguon: Vec<Lech>,
    ) -> KetQua {
        let chuan = self.gop();
        let khop = chuan
            .keys()
            .filter(|m| {
                !lech
                    .iter()
                    .chain(&thieu_nguon)
                    .any(|l| l.ma.as_str() == **m)
            })
            .count();
        KetQua {
            mau: self.mau.clone(),
            muc,
            khop,
            tong: chuan.len(),
            noi_dung_doi,
            lech,
            thieu_nguon,
        }
    }

    pub fn doi_chieu(&self, dong: &[Dong]) -> KetQua {
        let mut lech = self.so_voi(dong);
        lech.retain(|l| !self.la_ngoai_le(l));
        let mut thieu = self.thieu_nguon();
        thieu.retain(|l| !self.la_ngoai_le(l));
        let doi = self.ma_bam != ma_bam(dong);
        let muc = if doi || !lech.is_empty() {
            Muc::ChuaDoiChieu
        } else if self.khop_van_ban_goc(dong) {
            Muc::KhopVanBanGoc
        } else if thieu.is_empty() {
            Muc::KhopHaiNguon
        } else {
            Muc::ChuaDoiChieu
        };
        self.ket_qua(muc, doi, lech, thieu)
    }
}

pub fn tat_ca() -> &'static [MauChuan] {
    static BANG: LazyLock<Vec<MauChuan>> = LazyLock::new(|| {
        TEP.iter()
            .filter_map(|(_, t)| serde_json::from_str(t).ok())
            .collect()
    });
    BANG.as_slice()
}

pub fn mau(goi: &str, bao_cao: &str) -> Option<&'static MauChuan> {
    tat_ca()
        .iter()
        .find(|m| m.goi == goi && m.bao_cao == bao_cao)
}

pub(crate) fn doi_chieu_goi(
    goi: &str,
    bao_cao: &str,
    mau_in: &str,
    chi_tieu: &[IndicatorDef],
) -> KetQua {
    static DA_SO: Mutex<BTreeMap<String, KetQua>> = Mutex::new(BTreeMap::new());
    let dong: Vec<Dong> = chi_tieu.iter().map(Dong::cua_goi).collect();
    let Some(m) = mau(goi, bao_cao) else {
        return KetQua {
            mau: mau_in.to_owned(),
            muc: Muc::ChuaDoiChieu,
            khop: 0,
            tong: 0,
            noi_dung_doi: false,
            lech: Vec::new(),
            thieu_nguon: Vec::new(),
        };
    };
    let khoa = format!("{goi} {bao_cao} {}", ma_bam(&dong));
    DA_SO
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .entry(khoa)
        .or_insert_with(|| m.doi_chieu(&dong))
        .clone()
}

pub fn cau_to_khai(so_hieu: &str) -> String {
    let Some(m) = mau(TO_KHAI, so_hieu) else {
        return format!("Mẫu {so_hieu} chưa đối chiếu, chưa có bảng mẫu chuẩn.");
    };
    let ngay = ngay_viet(&m.ngay_doi_chieu);
    let mut thieu = m.thieu_nguon();
    thieu.retain(|l| !m.la_ngoai_le(l));
    if m.ma_bam.is_empty() {
        let kq = m.ket_qua(Muc::ChuaDoiChieu, false, Vec::new(), thieu);
        return format!(
            "Mẫu {so_hieu} của {} chưa đối chiếu; hai trang công khai ghi giống nhau {}/{} mã, xem ngày {ngay}.",
            m.van_ban, kq.khop, kq.tong
        );
    }
    let lech: Vec<Lech> = m
        .lech_da_biet
        .iter()
        .flat_map(|g| g.ma.iter().map(|ma| Lech::moi(ma, g.phan, g.ly_do.clone())))
        .collect();
    let muc = if lech.is_empty() && thieu.is_empty() {
        Muc::KhopHaiNguon
    } else {
        Muc::ChuaDoiChieu
    };
    format!(
        "Mẫu {}, {}, đối chiếu ngày {ngay}.",
        m.ket_qua(muc, false, lech, thieu).cau(),
        m.van_ban
    )
}

pub fn ngay_viet(iso: &str) -> String {
    iso.rsplit('-').collect::<Vec<_>>().join("/")
}

pub fn ma_bam(dong: &[Dong]) -> String {
    const GOC: u128 = 0x6c62_272e_07bb_0142_62b8_2175_6295_c58d;
    const NHAN: u128 = 0x0000_0000_0100_0000_0000_0000_0000_013b;
    let mut h = GOC;
    let mut them = |s: &str, ngan: u8| {
        for b in s.bytes().chain([ngan]) {
            h = (h ^ u128::from(b)).wrapping_mul(NHAN);
        }
    };
    for d in dong {
        them(&d.ma, 0x1f);
        them(&d.ten, 0x1f);
        them(&d.cong_thuc, b'\n');
    }
    format!("{h:032x}")
}

const VIET_TAT: [(&str, &str); 9] = [
    ("tscđ", "tài sản cố định"),
    ("bđsđt", "bất động sản đầu tư"),
    ("bđs", "bất động sản"),
    ("tndn", "thu nhập doanh nghiệp"),
    ("gtgt", "giá trị gia tăng"),
    ("lnst", "lợi nhuận sau thuế"),
    ("sxkd", "sản xuất kinh doanh"),
    ("xdcb", "xây dựng cơ bản"),
    ("tntt", "thu nhập tính thuế"),
];

fn bo_phep_tinh(s: &str) -> String {
    let mut ra = String::new();
    let mut con = s;
    while let Some(i) = con.find(['(', '{']) {
        ra.push_str(&con[..i]);
        let sau = &con[i..];
        let het = if sau.starts_with('{') {
            sau.rfind('}')
        } else {
            sau.find(')')
        };
        match het {
            Some(j) if sau[..j].contains('=') => con = &sau[j + 1..],
            _ => {
                ra.push_str(&sau[..1]);
                con = &sau[1..];
            }
        }
    }
    ra.push_str(con);
    ra
}

fn chuan_ten(ten: &str) -> String {
    let s = bo_phep_tinh(&ten.to_lowercase().replace("(tntt)", ""));
    let mut w: Vec<&str> = s.split_whitespace().collect();
    if w.len() > 1 {
        let so = w[0].strip_suffix(['.', ')']).unwrap_or("");
        if (1..=4).contains(&so.len()) && so.bytes().all(|b| b.is_ascii_alphanumeric()) {
            w.remove(0);
        } else if w[1] == "-" && w[0].len() == 1 && w[0].as_bytes()[0].is_ascii_alphabetic() {
            w.drain(..2);
        }
    }
    let s = w
        .join(" ")
        .split(|c: char| !c.is_alphanumeric())
        .filter(|x| !x.is_empty())
        .map(|x| {
            VIET_TAT
                .iter()
                .find(|(a, _)| *a == x)
                .map_or(x, |(_, b)| *b)
        })
        .collect::<Vec<_>>()
        .join(" ")
        .replace("hoá", "hóa")
        .replace("luỹ", "lũy")
        .replace("uỷ", "ủy");
    s.strip_prefix("trong đó ").unwrap_or(&s).to_owned()
}

fn tuyen_tinh(s: &str) -> Option<BTreeMap<String, i32>> {
    let b: Vec<char> = s.trim().chars().collect();
    let mut ra = BTreeMap::new();
    let mut ngoai = vec![1];
    let mut dau = 1;
    let mut cho = true;
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            c if c.is_whitespace() => i += 1,
            c @ ('+' | '-') => {
                if cho && !(c == '-' && i == 0) {
                    return None;
                }
                dau = if c == '-' { -1 } else { 1 };
                cho = true;
                i += 1;
            }
            '(' => {
                if !cho {
                    return None;
                }
                ngoai.push(ngoai[ngoai.len() - 1] * dau);
                dau = 1;
                i += 1;
            }
            ')' => {
                if cho || ngoai.len() == 1 {
                    return None;
                }
                ngoai.pop();
                i += 1;
            }
            c => {
                let tu = i + usize::from(c == '[');
                let mut den = tu;
                while den < b.len() && b[den].is_ascii_alphanumeric() {
                    den += 1;
                }
                let ma: String = b[tu..den].iter().collect();
                let la_ma = ma.len() == 1 || ma.bytes().any(|x| x.is_ascii_digit());
                if !cho || !la_ma {
                    return None;
                }
                if c == '[' {
                    if b.get(den) != Some(&']') {
                        return None;
                    }
                    den += 1;
                }
                if ra.insert(ma, ngoai[ngoai.len() - 1] * dau).is_some() {
                    return None;
                }
                cho = false;
                dau = 1;
                i = den;
            }
        }
    }
    (!cho && ngoai.len() == 1).then_some(ra)
}

fn chuan_cong(s: &str) -> String {
    if s.trim().is_empty() {
        return String::new();
    }
    s.replace(['–', '−'], "-")
        .split('=')
        .map(|p| match tuyen_tinh(p) {
            Some(m) => m
                .iter()
                .map(|(ma, d)| format!("{}{ma}", if *d > 0 { '+' } else { '-' }))
                .collect::<String>(),
            None => p
                .chars()
                .filter(|c| !c.is_whitespace() && !"[]()".contains(*c))
                .map(|c| if "×*".contains(c) { 'x' } else { c })
                .collect::<String>(),
        })
        .collect::<Vec<_>>()
        .join("=")
}

#[cfg(test)]
mod kiem_thu;
