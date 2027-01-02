#!/usr/bin/env python3
"""Bảng tính độc lập của bộ kiểm số liệu (VAB-GOV-002).

Đọc một bộ sổ là danh sách sự kiện nghiệp vụ, tự định khoản theo chế độ kế toán, rồi tính số dư,
B01, B02, B03, tờ khai 01/GTGT, tồn kho và bảng lương. Chỉ dùng thư viện chuẩn Python.
Không đọc, không gọi mã VAB.

Căn cứ của từng cách tính ghi trong tests/golden/CAN-CU.md.
"""
import json
import sys
from collections import defaultdict
from datetime import date, timedelta
from pathlib import Path

# Thuế TNCN từ kỳ tính thuế 2026: Luật 109/2025/QH15 (biểu 5 bậc), Nghị quyết 110/2025/UBTVQH15 (giảm trừ).
GIAM_TRU_BAN_THAN = 15_500_000
GIAM_TRU_PHU_THUOC = 6_200_000
BIEU_THUE = [(10_000_000, 5), (30_000_000, 10), (60_000_000, 20), (100_000_000, 30), (None, 35)]
# Bảo hiểm bắt buộc, phần trăm trên tiền lương đóng bảo hiểm.
BH_NGUOI_LD = {"3383": 80, "3384": 15, "3386": 10}  # phần nghìn
BH_DOANH_NGHIEP = {"3383": 175, "3384": 30, "3386": 10, "3382": 20}  # phần nghìn

THU_CHI = {"tien_mat": "111", "ngan_hang": "112"}


def lam_tron(tu, mau):
    """tu / mau, làm tròn nửa lên, cho số không âm."""
    return (2 * tu + mau) // (2 * mau)


def thue_tncn(thu_nhap_tinh_thue):
    if thu_nhap_tinh_thue <= 0:
        return 0
    tong, san = 0, 0
    for tran, phan_tram in BIEU_THUE:
        phan = (thu_nhap_tinh_thue if tran is None else min(thu_nhap_tinh_thue, tran)) - san
        if phan <= 0:
            break
        tong += phan * phan_tram
        san = tran
    return lam_tron(tong, 100)


def tien_thue_gtgt(tien, ma):
    return lam_tron(tien * int(ma), 100) if ma not in ("KCT", "0") else 0


def la_tien(tk, tuong_duong=()):
    return tk.startswith("11") or tk in tuong_duong


# Chỉ tiêu B03 (phương pháp trực tiếp) theo tài khoản đối ứng của dòng tiền (Thông tư 99/2025/TT-BTC, B03-DN).
# (tài khoản đối ứng, mã khi thu, mã khi chi); khớp theo tiền tố, dòng đầu khớp thì dùng.
B03_DOI_UNG = [
    ("128", "24", "23"),  # tiền gửi có kỳ hạn không phải tương đương tiền: cho vay, mua công cụ nợ
    ("1332", "21", "21"), ("133", "02", "02"), ("131", "01", "01"), ("3331", "01", "07"), ("3334", "05", "05"),
    ("334", "03", "03"), ("331", "02", "02"), ("511", "01", "01"), ("515", "27", "27"),
    ("6351", "04", "04"), ("6358", "07", "07"),  # chi phí đi vay; chi phí tài chính khác (quyết định 30/12/2026, VAB-REP-021)
    ("335", "02", "02"),  # chi phí phải trả không phải lãi vay; trả lãi đã trích vào 04, xem `tra_lai`
    ("642", "02", "02"), ("641", "02", "02"), ("15", "02", "02"), ("211", "21", "21"), ("3411", "33", "34"),
    ("4111", "31", "31"), ("711", "06", "06"), ("811", "07", "07"), ("141", "06", "07"), ("242", "02", "02"),
]


def ma_b03(doi_ung, thu):
    for tien_to, khi_thu, khi_chi in B03_DOI_UNG:
        if doi_ung.startswith(tien_to):
            return khi_thu if thu else khi_chi
    raise ValueError(f"chưa có quy tắc B03 cho đối ứng {doi_ung}")


class So:
    def __init__(s):
        s.but_toan = []  # (ngay, tk_no, tk_co, tien, dt_no, dt_co, ket_chuyen)
        s.kho = []  # (ngay, thu_tu, loai, mat_hang, sl, tien, chi_so_but_toan)
        s.mat_hang = {}
        s.tai_san = {}
        s.nhan_vien = {}
        s.bang_luong = {}
        s.hoa_don = []  # (ngay, chieu, tien_chua_thue, thue_suat, tien_thue)
        s.khau_tru = []  # (ngay, so_tien)
        s.thu_tu = 0
        s.ngoai_te = defaultdict(int)  # tài khoản tiền -> số nguyên tệ (phần trăm đơn vị)
        s.ngoai_te_vnd = defaultdict(int)  # giá trị VND đang ghi sổ của số nguyên tệ đó
        s.chenh_lech_ty_gia = set()  # chỉ số bút toán đánh giá lại: vào B03 mã 61, không là luồng tiền
        s.khe_uoc = {}
        s.sot_511 = 0  # 521 của những tháng chỉ có hàng trả lại (dùng nhận chỗ lệch đã biết VAB-GL-002)
        s.lai_vay = set()  # chỉ số bút toán lãi vay: B02 mã 24 "trong đó: chi phí đi vay"
        s.tra_lai = set()  # chỉ số bút toán trả lãi đã trích trước (Nợ 335): tiền vào B03 mã 04
        s.tuong_duong = set()  # tài khoản được đánh dấu tương đương tiền (B01 mã 112, tính là tiền ở B03)

    def ghi(s, ngay, no, co, tien, dt_no=None, dt_co=None, ket_chuyen=False):
        if tien:
            s.but_toan.append((ngay, no, co, tien, dt_no, dt_co, ket_chuyen))

    def thanh_toan(s, e, doi_tuong):
        """Tài khoản đối ứng của mua, bán: công nợ (kèm đối tượng) hoặc tiền."""
        if e["thanh_toan"] == "credit":
            return None, doi_tuong
        return THU_CHI[{"cash": "tien_mat", "bank": "ngan_hang"}[e["thanh_toan"]]], None

    # ---------------------------------------------------------------- số dư
    def so_du(s, den, tu=None):
        """Số dư Nợ − Có theo tài khoản đến hết ngày `den`."""
        r = defaultdict(int)
        for ngay, no, co, tien, *_ in s.but_toan:
            if ngay <= den and (tu is None or ngay >= tu):
                r[no] += tien
                r[co] -= tien
        return r

    def so_du_doi_tuong(s, tk, den):
        r = defaultdict(int)
        for ngay, no, co, tien, dt_no, dt_co, *_ in s.but_toan:
            if ngay > den:
                continue
            if no.startswith(tk) and dt_no:
                r[dt_no] += tien
            if co.startswith(tk) and dt_co:
                r[dt_co] -= tien
        return r


def cong_thang(thang, n):
    y, m = int(thang[:4]), int(thang[5:7])
    t = y * 12 + (m - 1) + n
    return f"{t // 12:04d}-{t % 12 + 1:02d}"


def cuoi_thang(thang):
    y, m = int(thang[:4]), int(thang[5:7])
    dai = [31, 29 if y % 4 == 0 else 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31][m - 1]
    return f"{thang}-{dai:02d}"


def ap_dung(s, e):
    loai, ngay = e["loai"], e.get("ngay")
    if loai == "so_du_dau":
        no = [d for d in e["dong"] if d["ben"] == "N"]
        co = [d for d in e["dong"] if d["ben"] == "C"]
        assert sum(d["tien"] for d in no) == sum(d["tien"] for d in co), "số dư đầu không cân"
        for d in no:
            s.ghi("0000-00-00", d["tk"], "#", d["tien"], dt_no=d.get("doi_tuong"))
        for d in co:
            s.ghi("0000-00-00", "#", d["tk"], d["tien"], dt_co=d.get("doi_tuong"))
    elif loai == "mat_hang":
        s.mat_hang[e["ma"]] = e
    elif loai == "but_toan":
        for d in e["dong"]:
            s.ghi(ngay, d["no"], d["co"], d["tien"], d.get("dt_no"), d.get("dt_co"), ket_chuyen="911" in (d["no"], d["co"]))
    elif loai in ("mua_hang", "mua_dich_vu"):
        tk_co, dt = s.thanh_toan(e, e["doi_tuong"])
        tk_co = tk_co or "331"
        for d in e["dong"]:
            thue = tien_thue_gtgt(d["tien"], d["thue"])
            tk_no = s.mat_hang[d["mat_hang"]]["tk_kho"] if loai == "mua_hang" else d["tk"]
            s.ghi(ngay, tk_no, tk_co, d["tien"], dt_co=dt)
            s.ghi(ngay, "1331", tk_co, thue, dt_co=dt)
            s.hoa_don.append((ngay, "vao", d["tien"], d["thue"], thue))
            if loai == "mua_hang":
                s.thu_tu += 1
                s.kho.append((ngay, s.thu_tu, "nhap", d["mat_hang"], d["sl"], d["tien"], None))
    elif loai == "ban_hang":
        tk_no, dt = s.thanh_toan(e, e["doi_tuong"])
        tk_no = tk_no or "131"
        for d in e["dong"]:
            thue = tien_thue_gtgt(d["tien"], d["thue"])
            s.ghi(ngay, tk_no, "511", d["tien"], dt_no=dt)
            s.ghi(ngay, tk_no, "33311", thue, dt_no=dt)
            s.hoa_don.append((ngay, "ra", d["tien"], d["thue"], thue))
            if d.get("mat_hang"):
                s.thu_tu += 1
                s.kho.append((ngay, s.thu_tu, "xuat", d["mat_hang"], d["sl"], None, None))
    elif loai == "tra_lai_ban":
        tk_co, dt = s.thanh_toan(e, e["doi_tuong"])
        tk_co = tk_co or "131"
        for d in e["dong"]:
            thue = tien_thue_gtgt(d["tien"], d["thue"])
            s.ghi(ngay, "521", tk_co, d["tien"], dt_co=dt)
            s.ghi(ngay, "33311", tk_co, thue, dt_co=dt)
            s.hoa_don.append((ngay, "ra", -d["tien"], d["thue"], -thue))
            if d.get("mat_hang"):
                s.thu_tu += 1
                s.kho.append((ngay, s.thu_tu, "nhap_lai", d["mat_hang"], d["sl"], d["gia_von"], None))
    elif loai == "tinh_gia":
        tinh_gia_von(s, e["den"])
    elif loai == "khau_tru_thue":
        du = s.so_du(e["den"])
        so = min(max(du_cua(du, "133"), 0), max(-du_cua(du, "3331"), 0))
        s.ghi(e["den"], "33311", "1331", so)
        s.khau_tru.append((e["den"], so))
    elif loai == "tai_san":
        s.tai_san[e["ma"]] = dict(e, da_trich=0, so_ky=0)
    elif loai == "khau_hao":
        trich_khau_hao(s, e["thang"])
    elif loai == "nhan_vien":
        s.nhan_vien[e["ma"]] = e
    elif loai == "bang_luong":
        lap_bang_luong(s, e["thang"])
    elif loai == "tra_luong":
        for d in s.bang_luong[e["thang"]]:
            s.ghi(ngay, "334", THU_CHI["ngan_hang"], d["thuc_linh"])
    elif loai == "ket_chuyen":
        ket_chuyen(s, e["tu"], e["den"])
    elif loai == "ty_gia":
        pass  # tỷ giá nhập trước để VAB dùng; bảng tính lấy tỷ giá ngay trên sự kiện
    elif loai == "thu_ngoai_te":
        tien = lam_tron(e["nguyen_te"] * e["ty_gia"], 100)
        s.ghi(ngay, e["no"], e["co"], tien)
        s.ngoai_te[e["no"]] += e["nguyen_te"]
        s.ngoai_te_vnd[e["no"]] += tien
    elif loai == "danh_gia_lai":
        # Chênh lệch tỷ giá của tiền ngoại tệ cuối kỳ vào doanh thu (515) hoặc chi phí tài chính khác (6358).
        for tk, nguyen_te in s.ngoai_te.items():
            lech = lam_tron(nguyen_te * e["ty_gia"], 100) - s.ngoai_te_vnd[tk]
            s.ngoai_te_vnd[tk] += lech
            s.chenh_lech_ty_gia.add(len(s.but_toan))
            if lech > 0:
                s.ghi(ngay, tk, "515", lech)
            else:
                s.ghi(ngay, "6358", tk, -lech)
    elif loai == "khe_uoc":
        s.khe_uoc[e["ma"]] = dict(e, du=0, phat_sinh=[])
    elif loai == "giai_ngan":
        k = s.khe_uoc[e["khe_uoc"]]
        k["phat_sinh"].append((ngay, e["tien"]))
        s.ghi(ngay, THU_CHI["ngan_hang"], "3411", e["tien"])
    elif loai == "tinh_lai":
        for k in s.khe_uoc.values():
            lai = tien_lai(k, e["tu"], e["den"])
            s.lai_vay.add(len(s.but_toan))
            s.ghi(e["den"], "6351", "335", lai)
    elif loai == "tra_lai_vay":
        s.lai_vay.add(len(s.but_toan))
        s.ghi(ngay, "6351", e["co"], e["tien"])
    elif loai == "trich_lai_vay":
        s.lai_vay.add(len(s.but_toan))
        s.ghi(ngay, "6351", "335", e["tien"])
    elif loai == "tra_lai_da_trich":
        s.tra_lai.add(len(s.but_toan))
        s.ghi(ngay, "335", e["co"], e["tien"])
    elif loai == "quyet_toan_tam_ung":
        for d in e["dong"]:
            s.ghi(ngay, d["no"], "141", d["tien"])
        s.ghi(ngay, THU_CHI["ngan_hang"], "141", e.get("hoan_lai", 0))
    elif loai == "tk_tuong_duong_tien":
        s.tuong_duong.add(e["tk"])
    elif loai in ("doi_tuong", "kho"):
        pass  # danh mục, không có bút toán
    elif loai == "nhap_roi_huy":
        pass  # chứng từ ghi rồi hủy không được làm đổi báo cáo nào
    else:
        raise ValueError(f"sự kiện lạ: {loai}")


def tien_lai(k, tu, den):
    """Lãi theo dư nợ từng ngày, năm 365 ngày; tính cả ngày đầu và ngày cuối kỳ."""
    tong, ngay = 0, date.fromisoformat(tu)
    while ngay <= date.fromisoformat(den):
        tong += sum(tien for n, tien in k["phat_sinh"] if date.fromisoformat(n) <= ngay)
        ngay += timedelta(days=1)
    return lam_tron(tong * k["lai_suat"], 36_500)


def du_cua(du, tien_to):
    return sum(v for k, v in du.items() if k.startswith(tien_to))


def tinh_gia_von(s, den):
    """Bình quân gia quyền sau mỗi lần nhập (chuẩn mực 02, đoạn 13). Trong một ngày: nhập trước, xuất sau."""
    ton_sl, ton_tien = defaultdict(int), defaultdict(int)
    thu_tu_loai = {"nhap": 0, "nhap_lai": 1, "xuat": 2}
    moi = []
    for ngay, tt, loai, mh, sl, tien, da_tinh in sorted(s.kho, key=lambda k: (k[0], thu_tu_loai[k[2]], k[1])):
        tk_kho, tk_gv = s.mat_hang[mh]["tk_kho"], s.mat_hang[mh]["tk_gia_von"]
        if ngay > den:
            moi.append((ngay, tt, loai, mh, sl, tien, da_tinh))
            continue
        if loai == "xuat":
            assert sl <= ton_sl[mh], f"xuất quá tồn {mh} ngày {ngay}"
            gia = ton_tien[mh] if sl == ton_sl[mh] else lam_tron(ton_tien[mh] * sl, ton_sl[mh])
            ton_sl[mh] -= sl
            ton_tien[mh] -= gia
            if da_tinh is None:
                s.ghi(ngay, tk_gv, tk_kho, gia)
                da_tinh = gia
        else:
            ton_sl[mh] += sl
            ton_tien[mh] += tien
            if loai == "nhap_lai" and da_tinh is None:
                s.ghi(ngay, tk_kho, tk_gv, tien)
                da_tinh = tien
        moi.append((ngay, tt, loai, mh, sl, tien, da_tinh))
    s.kho = moi
    s.ton = {m: (ton_sl[m], ton_tien[m]) for m in s.mat_hang}


def trich_khau_hao(s, thang):
    """Đường thẳng theo tháng (Thông tư 45/2013/TT-BTC, Phụ lục 2).

    Mức tháng lấy phần nguyên, kỳ cuối nhận phần còn lại (thông tư không quy định cách làm tròn). Quy tắc "by_day":
    trích từ ngày đưa vào dùng, tính theo số ngày của tháng (điều 9 khoản 9), nên thêm một kỳ lẻ ở cuối.
    """
    for ts in s.tai_san.values():
        ngay = ts["ngay_su_dung"]
        dau = ngay[:7]
        quy_tac = ts.get("quy_tac", "next_month")
        if quy_tac == "next_month":
            dau = cong_thang(dau, 1)
        theo_ngay = quy_tac == "by_day" and int(ngay[8:]) != 1
        so_lan = ts["so_thang"] + (1 if theo_ngay else 0)
        if thang < dau or ts["so_ky"] >= so_lan:
            continue
        muc_thang = ts["nguyen_gia"] // ts["so_thang"]
        if ts["so_ky"] == so_lan - 1:
            muc = ts["nguyen_gia"] - ts["da_trich"]
        elif theo_ngay and ts["so_ky"] == 0:
            so_ngay = int(cuoi_thang(dau)[8:])
            muc = muc_thang * (so_ngay - int(ngay[8:]) + 1) // so_ngay
        else:
            muc = muc_thang
        ts["da_trich"] += muc
        ts["so_ky"] += 1
        co = "2141" if ts["kieu"] == "fixed" else "242"
        s.ghi(cuoi_thang(thang), ts["tk_chi_phi"], co, muc)


def lap_bang_luong(s, thang):
    ngay = cuoi_thang(thang)
    dong = []
    for nv in s.nhan_vien.values():
        luong, bh = nv["luong"], nv["luong_bao_hiem"]
        tru = {tk: lam_tron(bh * pn, 1000) for tk, pn in BH_NGUOI_LD.items()}
        so_phu_thuoc = sum(1 for tu in nv.get("phu_thuoc", []) if tu <= thang)
        tinh_thue = luong - sum(tru.values()) - GIAM_TRU_BAN_THAN - so_phu_thuoc * GIAM_TRU_PHU_THUOC
        thue = thue_tncn(tinh_thue)
        thuc_linh = luong - sum(tru.values()) - thue
        dong.append({"ma": nv["ma"], "luong": luong, "bao_hiem": sum(tru.values()), "thue": thue, "thuc_linh": thuc_linh})
        s.ghi(ngay, nv["tk_chi_phi"], "334", luong)
        for tk, v in tru.items():
            s.ghi(ngay, "334", tk, v)
        s.ghi(ngay, "334", "3335", thue)
        for tk, pn in BH_DOANH_NGHIEP.items():
            s.ghi(ngay, nv["tk_chi_phi"], tk, lam_tron(bh * pn, 1000))
    s.bang_luong[thang] = dong


DOANH_THU_CHI_PHI = ("5", "6", "7", "8")


def ket_chuyen(s, tu, den):
    """Kết chuyển doanh thu, chi phí sang 911 rồi sang 4212 (Thông tư 99/2025/TT-BTC, TK 911)."""
    du = s.so_du(den, tu)
    if du_cua(du, "521") and not du_cua(du, "511"):
        s.sot_511 += du_cua(du, "521")
    if du_cua(du, "521"):
        s.ghi(den, "511", "521", du_cua(du, "521"), ket_chuyen=True)
        du = s.so_du(den, tu)
    lai = 0
    for tk, v in sorted(du.items()):
        if not tk.startswith(DOANH_THU_CHI_PHI) or v == 0:
            continue
        if v < 0:
            s.ghi(den, tk, "911", -v, ket_chuyen=True)
        else:
            s.ghi(den, "911", tk, v, ket_chuyen=True)
        lai -= v
    if lai > 0:
        s.ghi(den, "911", "4212", lai, ket_chuyen=True)
    elif lai < 0:
        s.ghi(den, "4212", "911", -lai, ket_chuyen=True)


# ---------------------------------------------------------------- báo cáo
def b01(s, den):
    du = s.so_du(den)
    n = lambda *tk: sum(max(du_cua(du, t), 0) for t in tk)  # dư Nợ
    c = lambda *tk: sum(max(-du_cua(du, t), 0) for t in tk)  # dư Có
    theo_dt = {tk: s.so_du_doi_tuong(tk, den) for tk in ("131", "331")}
    no_dt = lambda tk: sum(v for v in theo_dt[tk].values() if v > 0)
    co_dt = lambda tk: sum(-v for v in theo_dt[tk].values() if v < 0)
    m = {}
    # Tiền mặt, tiền gửi âm: theo đúng cách VAB làm (tài liệu 10, mục 9), số dư ngược chiều không vào chỉ tiêu nào.
    m["111"] = n("111", "112", "113")
    m["112"] = n(*sorted(s.tuong_duong))
    m["110"] = m["111"] + m["112"]
    m["131"], m["132"] = no_dt("131"), no_dt("331")
    m["135"], m["137"] = n("141", "1388", "244"), n("1381")
    m["130"] = m["131"] + m["132"] + m["135"] + m["137"]
    m["141"] = sum(du_cua(du, str(t)) for t in range(151, 159))
    m["140"] = m["141"]
    m["161"], m["162"], m["163"] = n("242"), n("133"), n("3331", "3334", "3335")
    m["160"] = m["161"] + m["162"] + m["163"]
    m["100"] = m["110"] + m["130"] + m["140"] + m["160"]
    m["222"] = du_cua(du, "211")
    m["223"] = du_cua(du, "2141")
    m["221"] = m["222"] + m["223"]
    m["220"] = m["221"]
    m["200"] = m["220"]
    m["280"] = m["100"] + m["200"]
    m["311"], m["312"] = co_dt("331"), co_dt("131")
    m["314"], m["315"], m["316"] = c("3331", "3334", "3335"), c("334"), c("335")
    m["320"] = c("3382", "3383", "3384", "3386", "3388")
    m["321"] = c("3411")
    m["310"] = sum(m[k] for k in ("311", "312", "314", "315", "316", "320", "321"))
    m["300"] = m["310"]
    m["411a"] = -du_cua(du, "41111")
    m["411b"] = -du_cua(du, "41112")
    m["411"] = m["411a"] + m["411b"]
    m["412"] = -du_cua(du, "4112")
    m["413"] = -du_cua(du, "4113")
    m["414"] = -du_cua(du, "4118")
    m["420a"] = -du_cua(du, "4211")
    chua_ket_chuyen = -sum(v for k, v in du.items() if k.startswith(DOANH_THU_CHI_PHI) or k == "911")
    m["420b"] = -du_cua(du, "4212") + chua_ket_chuyen
    m["420"] = m["420a"] + m["420b"]
    m["400"] = m["411"] + m["412"] + m["413"] + m["414"] + m["420"]
    m["440"] = m["300"] + m["400"]
    return m


def b02(s, tu, den):
    """Số phát sinh trong kỳ, không tính bút toán kết chuyển."""
    no, co = defaultdict(int), defaultdict(int)
    for ngay, tk_no, tk_co, tien, _, _, kc in s.but_toan:
        if tu <= ngay <= den and not kc:
            no[tk_no] += tien
            co[tk_co] += tien
    thuan_no = lambda t: du_cua(no, t) - du_cua(co, t)
    m = {}
    m["01"] = -thuan_no("511")
    m["02"] = thuan_no("521")
    m["10"] = m["01"] - m["02"]
    m["11"] = thuan_no("632")
    m["20"] = m["10"] - m["11"]
    m["22"] = -thuan_no("515")
    m["23"] = thuan_no("635")
    m["24"] = sum(b[3] for i, b in enumerate(s.but_toan) if i in s.lai_vay and tu <= b[0] <= den)
    m["25"] = thuan_no("641")
    m["26"] = thuan_no("642")
    m["30"] = m["20"] + m["22"] - m["23"] - m["25"] - m["26"]
    m["31"] = -thuan_no("711")
    m["32"] = thuan_no("811")
    m["40"] = m["31"] - m["32"]
    m["50"] = m["30"] + m["40"]
    m["51"] = thuan_no("8211")
    m["60"] = m["50"] - m["51"]
    return m


MA_B03 = ["01", "02", "03", "04", "05", "06", "07", "21", "23", "24", "27", "31", "33", "34"]


def b03(s, tu, den):
    """Phương pháp trực tiếp: mỗi dòng tiền vào một chỉ tiêu theo tài khoản đối ứng."""
    m = {k: 0 for k in MA_B03}
    tien_te = ("111", "112", "113", *sorted(s.tuong_duong))
    la = lambda t: la_tien(t, s.tuong_duong)
    ty_gia = 0
    for i, (ngay, no, co, tien, *_) in enumerate(s.but_toan):
        if not (tu <= ngay <= den) or la(no) == la(co):
            continue  # chuyển giữa hai tài khoản tiền, tương đương tiền không là luồng tiền
        thu = la(no)
        if i in s.chenh_lech_ty_gia:
            ty_gia += tien if thu else -tien
        elif i in s.tra_lai:
            m["04"] -= tien
        else:
            m[ma_b03(co if thu else no, thu)] += tien if thu else -tien
    m["20"] = sum(m[k] for k in ("01", "02", "03", "04", "05", "06", "07"))
    m["30"] = m["21"] + m["23"] + m["24"] + m["27"]
    m["40"] = m["31"] + m["33"] + m["34"]
    m["50"] = m["20"] + m["30"] + m["40"]
    truoc = [b for b in s.but_toan if b[0] < tu]
    m["60"] = sum((b[3] if la(b[1]) else 0) - (b[3] if la(b[2]) else 0) for b in truoc)
    m["61"] = ty_gia
    # Tiền cuối kỳ: cùng quy tắc với B01, số dư ngược chiều không vào chỉ tiêu nào (tài liệu 10, mục 9).
    du = s.so_du(den)
    m["70"] = sum(max(du_cua(du, t), 0) for t in tien_te)
    return m


def gtgt01(s, tu, den):
    """Tờ khai 01/GTGT (Thông tư 80/2021/TT-BTC): thuế suất 8% khai cùng dòng 10% và phụ lục giảm thuế."""
    ra, vao = defaultdict(int), defaultdict(int)
    thue_ra, thue_vao = defaultdict(int), defaultdict(int)
    for ngay, chieu, tien, ts, thue in s.hoa_don:
        if tu <= ngay <= den:
            (ra if chieu == "ra" else vao)[ts] += tien
            (thue_ra if chieu == "ra" else thue_vao)[ts] += thue
    m = {}
    m["23"] = sum(vao.values())
    m["24"] = sum(thue_vao.values())
    m["25"] = m["24"]
    m["26"] = ra["KCT"]
    m["29"] = ra["0"]
    m["30"], m["31"] = ra["5"], thue_ra["5"]
    m["32"], m["33"] = ra["10"] + ra["8"], thue_ra["10"] + thue_ra["8"]
    m["27"] = m["29"] + m["30"] + m["32"]
    m["28"] = m["31"] + m["33"]
    m["34"] = m["26"] + m["27"]
    m["35"] = m["28"]
    m["36"] = m["35"] - m["25"]
    return m


def tinh(bo):
    """Trả về kết quả mong đợi của một bộ sổ."""
    s = So()
    for e in bo["su_kien"]:
        ap_dung(s, e)
    tu, den = bo["ky"]["tu"], bo["ky"]["den"]
    so_du = {k: v for k, v in s.so_du(den).items() if v and k != "#"}
    kq = {
        "so_du": dict(sorted(so_du.items())),
        "B01": b01(s, den),
        "B02": b02(s, tu, den),
        "B02_thang": {},
        "B03": b03(s, tu, den),
        "01GTGT": {},
        "ton_kho": {m: {"sl": sl, "tien": t} for m, (sl, t) in getattr(s, "ton", {}).items()},
        "bang_luong": s.bang_luong,
        "phu": {},  # số theo một cách hiểu khác, chỉ dùng để nhận đúng chỗ lệch đã biết (lech-da-biet.csv)
    }
    for thang in bo["ky"]["thang"]:
        kq["01GTGT"][thang] = gtgt01(s, f"{thang}-01", cuoi_thang(thang))
        kq["B02_thang"][thang] = b02(s, f"{thang}-01", cuoi_thang(thang))
        dau, cuoi = f"{thang}-01", cuoi_thang(thang)
        kq["phu"][f"01GTGT {thang}"] = {
            "23_khong_kct": sum(h[2] for h in s.hoa_don if h[1] == "vao" and h[3] != "KCT" and dau <= h[0] <= cuoi)
        }
    if s.sot_511:
        kq["phu"]["CDPS"] = {
            "511_chi_co_tra_lai": s.sot_511,
            "421_chi_co_tra_lai": sum(v for k, v in so_du.items() if k.startswith("421")) - s.sot_511,
        }
    assert sum(so_du.values()) == 0, "Nợ khác Có"
    bi_loai = sum(max(-du_cua(so_du, t), 0) for t in ("111", "112", "113"))  # tiền âm, không vào chỉ tiêu nào
    assert kq["B01"]["280"] - kq["B01"]["440"] == bi_loai, f"tài sản {kq['B01']['280']} khác nguồn vốn {kq['B01']['440']}"
    b3 = kq["B03"]
    assert b3["70"] == kq["B01"]["110"], "tiền cuối kỳ của B03 khác B01"
    assert b3["50"] + b3["60"] + b3["61"] + bi_loai == b3["70"], "B03: đầu kỳ cộng lưu chuyển khác cuối kỳ"
    for ma in kq["B02"]:
        assert kq["B02"][ma] == sum(t[ma] for t in kq["B02_thang"].values()), f"B02 mã {ma}: cộng tháng khác cả kỳ"
    return kq


if __name__ == "__main__":
    for tep in sys.argv[1:]:
        bo = json.loads(Path(tep).read_text(encoding="utf-8"))
        print(json.dumps(tinh(bo), ensure_ascii=False, indent=1))
