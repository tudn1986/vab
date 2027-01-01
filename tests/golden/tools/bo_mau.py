#!/usr/bin/env python3
"""Bộ dữ liệu B, C (tệp 12 của hồ sơ audit ngày 29/12/2026, ca GOLD-B và GOLD-C) viết dưới dạng sự kiện.

Ghi `B/bo.json`, `C/bo.json` gồm sự kiện, lời gọi API và kết quả do tinh.py tính. Trước khi ghi, kết quả
của tinh.py phải trùng số tính tay của hồ sơ audit (HAI cách tính độc lập với nhau và với VAB).
Dùng: python3 bo_mau.py            ghi lại hai tệp
      python3 bo_mau.py --kiem     chỉ so tệp đã ghi với bản tính lại, thoát 1 nếu khác
"""
import csv
import json
import sys
from pathlib import Path

import sinh
import tinh

GOC = Path(__file__).resolve().parent.parent


def bt(no, co, so, **k):
    return dict(no=no, co=co, tien=so, **k)


def e(loai, **k):
    return dict(loai=loai, **k)


def d(ngay):
    return "2026-" + ngay


def dong(mat_hang=None, sl=None, tien=0, thue="10", tk=None):
    r = {"tien": tien, "thue": thue}
    if mat_hang:
        r.update(mat_hang=mat_hang, sl=sl)
    if tk:
        r["tk"] = tk
    return r


def bo_b():
    """Mua, bán, kho, công nợ, thuế GTGT, ngoại tệ, kết chuyển."""
    ev = [
        e("doi_tuong", ma="KH1", kieu="customer"), e("doi_tuong", ma="NCC1", kieu="supplier"),
        e("doi_tuong", ma="NCC2", kieu="supplier"), e("kho", ma="K1"),
        e("mat_hang", ma="H1", tk_kho="156", tk_gia_von="632"),
        e("so_du_dau", dong=[{"tk": "111", "ben": "N", "tien": 200_000_000}, {"tk": "112", "ben": "N", "tien": 800_000_000},
                             {"tk": "4118", "ben": "C", "tien": 1_000_000_000}]),
        e("ty_gia", ngay=d("01-22"), ngoai_te="USD", ty_gia=25000), e("ty_gia", ngay=d("01-31"), ngoai_te="USD", ty_gia=25400),
        e("mua_hang", ngay=d("01-05"), doi_tuong="NCC1", thanh_toan="credit", dong=[dong("H1", 100, 10_000_000)]),
        e("mua_hang", ngay=d("01-08"), doi_tuong="NCC1", thanh_toan="credit", dong=[dong("H1", 100, 13_000_000)]),
        e("ban_hang", ma="ban1", ngay=d("01-10"), doi_tuong="KH1", thanh_toan="credit", dong=[dong("H1", 120, 24_000_000)]),
        e("tra_lai_ban", ngay=d("01-12"), goc="ban1", doi_tuong="KH1", thanh_toan="credit",
          dong=[dict(dong("H1", 10, 2_000_000), gia_von=1_150_000)]),
        e("but_toan", ngay=d("01-15"), dong=[bt("112", "131", 20_000_000, dt_co="KH1")]),
        e("but_toan", ngay=d("01-18"), dong=[bt("331", "112", 15_000_000, dt_no="NCC1")]),
        # Trả tiền mặt 5,5 triệu có thuế vẫn được khấu trừ vì người lập không đánh dấu không khấu trừ (xem GIAI-THICH.md).
        e("mua_dich_vu", ngay=d("01-20"), doi_tuong="NCC2", thanh_toan="cash", dong=[dong(tien=5_000_000, tk="6427")]),
        e("thu_ngoai_te", ngay=d("01-22"), no="112", co="711", ngoai_te="USD", nguyen_te=100_000, ty_gia=25000),
        e("tinh_gia", den=d("01-31")),
        e("danh_gia_lai", ngay=d("01-31"), ty_gia=25400),
        e("khau_tru_thue", tu=d("01-01"), den=d("01-31")),
        e("ket_chuyen", tu=d("01-01"), den=d("01-31")),
    ]
    ky = {"tu": d("01-01"), "den": d("01-31"), "thang": ["2026-01"]}
    tay = {
        "so_du": {"111": 194_500_000, "112": 830_400_000, "131": 4_200_000, "1331": 600_000, "156": 10_350_000,
                  "331": -10_300_000, "4118": -1_000_000_000, "4212": -29_750_000},
        "01GTGT": {"25": 2_800_000, "34": 22_000_000, "35": 2_200_000},
        "B02": {"01": 24_000_000, "02": 2_000_000, "10": 22_000_000, "11": 12_650_000, "20": 9_350_000, "50": 29_750_000},
        "B03": {"50": 24_500_000, "60": 1_000_000_000, "61": 400_000, "70": 1_024_900_000},
        "ton_kho": {"H1": {"sl": 90, "tien": 10_350_000}},
    }
    return {"ten": "B", "ky": ky, "su_kien": ev}, tay


def bo_c():
    """Lương, thuế TNCN, tài sản, chi phí trả trước, vay, tạm ứng, hủy chứng từ."""
    ev = [
        e("doi_tuong", ma="NVT", kieu="employee"), e("doi_tuong", ma="NH1", kieu="supplier"),
        e("so_du_dau", dong=[{"tk": "112", "ben": "N", "tien": 500_000_000}, {"tk": "4118", "ben": "C", "tien": 500_000_000}]),
        e("but_toan", ngay=d("01-05"), dong=[bt("211", "112", 120_000_000), bt("1332", "112", 12_000_000)]),
        e("but_toan", ngay=d("01-05"), dong=[bt("242", "112", 12_000_000)]),
        e("tai_san", ma="M1", kieu="fixed", nguyen_gia=120_000_000, so_thang=60, ngay_su_dung=d("01-05"), tk_chi_phi="6424", quy_tac="next_month"),
        e("tai_san", ma="CC1", kieu="prepaid", nguyen_gia=12_000_000, so_thang=12, ngay_su_dung=d("01-05"), tk_chi_phi="6423", quy_tac="same_month"),
        e("khau_hao", thang="2026-01"),
        e("khau_hao", thang="2026-02"),
        e("nhan_vien", ma="NV1", luong=30_000_000, luong_bao_hiem=30_000_000, phu_thuoc=[], tk_chi_phi="6421"),
        e("bang_luong", thang="2026-02"),
        e("tra_luong", thang="2026-02", ngay=d("02-28")),
        e("khe_uoc", ma="KU1", ben_cho_vay="NH1", so_tien=100_000_000, lai_suat=10, ngay_vay=d("02-01"), dao_han=d("12-31")),
        e("giai_ngan", ngay=d("02-01"), khe_uoc="KU1", tien=100_000_000),
        e("tinh_lai", tu=d("02-01"), den=d("02-28"), khe_uoc=["KU1"]),
        e("nhap_roi_huy", ngay=d("02-10"), dong=[bt("6427", "112", 7_777_777)]),
        e("but_toan", ngay=d("02-10"), dong=[bt("141", "112", 5_000_000, dt_no="NVT")]),
        e("quyet_toan_tam_ung", ngay=d("02-20"), nhan_vien="NVT", dong=[bt("6427", "141", 4_000_000)], hoan_lai=1_000_000),
        e("ket_chuyen", tu=d("01-01"), den=d("01-31")),
        e("ket_chuyen", tu=d("02-01"), den=d("02-28")),
    ]
    ky = {"tu": d("01-01"), "den": d("02-28"), "thang": ["2026-01", "2026-02"]}
    tay = {
        "so_du": {"112": 425_785_000, "1332": 12_000_000, "211": 120_000_000, "2141": -2_000_000, "242": 10_000_000,
                  "3335": -635_000, "3383": -7_650_000, "3384": -1_350_000, "3386": -600_000, "3382": -600_000,
                  "3411": -100_000_000, "335": -767_123, "4118": -500_000_000, "4212": 45_817_123},
        "B02": {"50": -45_817_123},
    }
    return {"ten": "C", "ky": ky, "su_kien": ev}, tay


def bo_a():
    """Bộ A: đọc input/*.csv; số đối chiếu là expected/trial_balance.csv (tính từ trước, tools/compute_expected.py)."""
    goc = GOC / "A"
    doc = lambda ten: list(csv.DictReader((goc / ten).read_text(encoding="utf-8-sig").splitlines()))
    # Bộ A dùng tài khoản tổng hợp; TT99 ghi vào tài khoản chi tiết đầu tiên, 421 tách năm trước và năm nay.
    ma = {"411": "41111", "133": "1331", "3331": "33311", "641": "6411", "642": "6421"}
    ev = [e("doi_tuong", ma=r["party"], kieu=r["kind"]) for r in doc("input/parties.csv")]
    dau = []
    for r in doc("input/opening.csv"):
        no = int(r["debit"])
        dong_dau = {"tk": "4211" if r["account"] == "421" else ma.get(r["account"], r["account"]), "ben": "N" if no else "C", "tien": no or int(r["credit"])}
        if r["party"]:
            dong_dau["doi_tuong"] = r["party"]
        dau.append(dong_dau)
    ev.append(e("so_du_dau", dong=dau))
    chung_tu = {}
    for r in doc("input/vouchers.csv"):
        ct = chung_tu.setdefault(r["voucher_no"], {"ngay": r["date"], "no": [], "co": []})
        tk = "4212" if r["account"] == "421" else ma.get(r["account"], r["account"])
        ben = "no" if int(r["debit"]) else "co"
        ct[ben].append([tk, r["party"], int(r["debit"]) or int(r["credit"])])
    for ct in chung_tu.values():
        lines, no, co = [], ct["no"], ct["co"]
        while no and co:
            so = min(no[0][2], co[0][2])
            dg = bt(no[0][0], co[0][0], so)
            if no[0][1]:
                dg["dt_no"] = no[0][1]
            if co[0][1]:
                dg["dt_co"] = co[0][1]
            lines.append(dg)
            for ds in (no, co):
                ds[0][2] -= so
                if not ds[0][2]:
                    ds.pop(0)
        ev.append(e("but_toan", ngay=ct["ngay"], dong=lines))
    ky = {"tu": d("01-01"), "den": d("01-31"), "thang": ["2026-01"]}
    du = {}
    for r in doc("expected/trial_balance.csv"):
        v = int(r["close_debit"]) - int(r["close_credit"])
        if v:
            du[r["account"]] = v
    return {"ten": "A", "ky": ky, "su_kien": ev}, {"so_du": du}


def bo_d():
    """Chỉ tiêu B01 mà bộ A, B, C không chạm: người mua trả trước và trả trước người bán (không bù trừ giữa các đối
    tượng), tiền mặt âm, tương đương tiền, tạm ứng, phải thu khác, tài sản thiếu, lương còn nợ, vốn cổ phần."""
    ev = [
        e("doi_tuong", ma="KH1", kieu="customer"), e("doi_tuong", ma="KH2", kieu="customer"),
        e("doi_tuong", ma="NCC1", kieu="supplier"), e("doi_tuong", ma="NCC2", kieu="supplier"),
        e("doi_tuong", ma="NVT", kieu="employee"),
        e("tk_tuong_duong_tien", tk="1281"),
        e("so_du_dau", dong=[
            {"tk": "111", "ben": "N", "tien": 10_000_000}, {"tk": "112", "ben": "N", "tien": 500_000_000},
            {"tk": "1281", "ben": "N", "tien": 50_000_000}, {"tk": "141", "ben": "N", "tien": 3_000_000, "doi_tuong": "NVT"},
            {"tk": "1388", "ben": "N", "tien": 2_000_000, "doi_tuong": "NVT"}, {"tk": "1381", "ben": "N", "tien": 1_500_000},
            {"tk": "334", "ben": "C", "tien": 8_000_000, "doi_tuong": "NVT"}, {"tk": "4112", "ben": "C", "tien": 20_000_000},
            {"tk": "41112", "ben": "C", "tien": 30_000_000}, {"tk": "113", "ben": "N", "tien": 700_000},
            {"tk": "41111", "ben": "C", "tien": 509_200_000}]),
        e("but_toan", ngay=d("01-05"), dong=[bt("131", "511", 7_000_000, dt_no="KH1")]),
        e("but_toan", ngay=d("01-08"), dong=[bt("112", "131", 4_000_000, dt_co="KH2")]),
        e("but_toan", ngay=d("01-10"), dong=[bt("6427", "331", 6_000_000, dt_co="NCC1")]),
        e("but_toan", ngay=d("01-12"), dong=[bt("331", "112", 2_500_000, dt_no="NCC2")]),
        e("but_toan", ngay=d("01-15"), dong=[bt("1281", "112", 5_000_000)]),
        e("but_toan", ngay=d("01-20"), dong=[bt("112", "111", 12_000_000)]),
        e("ket_chuyen", tu=d("01-01"), den=d("01-31")),
    ]
    ky = {"tu": d("01-01"), "den": d("01-31"), "thang": ["2026-01"]}
    tay = {
        "so_du": {"111": -2_000_000, "112": 508_500_000, "113": 700_000, "1281": 55_000_000, "131": 3_000_000, "1381": 1_500_000,
                  "1388": 2_000_000, "141": 3_000_000, "331": -3_500_000, "334": -8_000_000, "4112": -20_000_000,
                  "41111": -509_200_000, "41112": -30_000_000, "4212": -1_000_000},
        "B01": {"111": 509_200_000, "112": 55_000_000, "110": 564_200_000, "131": 7_000_000, "132": 2_500_000,
                "135": 5_000_000, "137": 1_500_000, "280": 580_200_000, "311": 6_000_000, "312": 4_000_000,
                "315": 8_000_000, "411a": 509_200_000, "411b": 30_000_000, "412": 20_000_000, "420b": 1_000_000,
                "440": 578_200_000},
        "B02": {"01": 7_000_000, "26": 6_000_000, "50": 1_000_000},
        "B03": {"01": 4_000_000, "02": -2_500_000, "50": 1_500_000, "60": 560_700_000, "70": 564_200_000},
    }
    return {"ten": "D", "ky": ky, "su_kien": ev}, tay


def bo_e():
    """Kỳ cuối của khấu hao và phân bổ, nơi phần dư làm tròn dồn vào: chi phí trả trước 10 triệu chia 3 tháng và
    tài sản 40 triệu trích 3 tháng theo ngày từ 17/1 (thêm một kỳ lẻ ở tháng 4). Thời gian ngắn để sổ đi hết vòng đời."""
    ev = [
        e("so_du_dau", dong=[{"tk": "111", "ben": "N", "tien": 50_000_000}, {"tk": "112", "ben": "N", "tien": 700_000_000},
                             {"tk": "41111", "ben": "C", "tien": 750_000_000}]),
        e("but_toan", ngay=d("01-02"), dong=[bt("242", "112", 10_000_000), bt("211", "112", 40_000_000)]),
        e("tai_san", ma="CC9", kieu="prepaid", nguyen_gia=10_000_000, so_thang=3, ngay_su_dung=d("01-03"), tk_chi_phi="6423", quy_tac="same_month"),
        e("tai_san", ma="TS9", kieu="fixed", nguyen_gia=40_000_000, so_thang=3, ngay_su_dung=d("01-17"), tk_chi_phi="6424", quy_tac="by_day"),
    ]
    thang = [f"2026-{m:02d}" for m in range(1, 6)]
    for t in thang:
        ev += [e("khau_hao", thang=t), e("ket_chuyen", tu=f"{t}-01", den=tinh.cuoi_thang(t))]
    ky = {"tu": d("01-01"), "den": d("05-31"), "thang": thang}
    # Mức tháng: 10.000.000 : 3 = 3.333.333 (kỳ cuối 3.333.334). 40.000.000 : 3 = 13.333.333; tháng 1 dùng 15 trên
    # 31 ngày: 6.451.612; tháng 4 nhận phần còn lại 40.000.000 - 6.451.612 - 2 x 13.333.333 = 6.881.722.
    tay = {
        "so_du": {"111": 50_000_000, "112": 650_000_000, "211": 40_000_000, "2141": -40_000_000, "41111": -750_000_000,
                  "4212": 50_000_000},
        "B01": {"111": 700_000_000, "222": 40_000_000, "223": -40_000_000, "280": 700_000_000, "411a": 750_000_000,
                "420b": -50_000_000, "440": 700_000_000},
        "B02": {"26": 50_000_000, "50": -50_000_000},
        "B02_thang": {"2026-01": {"26": 9_784_945}, "2026-02": {"26": 16_666_666}, "2026-03": {"26": 16_666_667},
                      "2026-04": {"26": 6_881_722}, "2026-05": {"26": 0}},
        "B03": {"21": -40_000_000, "50": -50_000_000, "60": 750_000_000, "70": 700_000_000},
    }
    return {"ten": "E", "ky": ky, "su_kien": ev}, tay


def bo_f():
    """Chi phí đi vay (TK 6351) và chi phí tài chính khác (TK 6358): trả thẳng, trích trước rồi trả, 335 dùng chung."""
    ev = [
        e("doi_tuong", ma="KT1", kieu="supplier"),
        e("so_du_dau", dong=[{"tk": "112", "ben": "N", "tien": 60_000_000}, {"tk": "41111", "ben": "C", "tien": 60_000_000}]),
        e("but_toan", ngay=d("01-02"), dong=[bt("112", "3411", 200_000_000)]),
        e("tra_lai_vay", ngay=d("01-10"), co="112", tien=2_000_000),
        e("trich_lai_vay", ngay=d("01-31"), tien=900_000),
        e("but_toan", ngay=d("01-31"), dong=[bt("6427", "335", 3_000_000, dt_co="KT1")]),
        e("ket_chuyen", tu=d("01-01"), den=d("01-31")),
        e("tra_lai_da_trich", ngay=d("02-05"), co="112", tien=600_000),
        e("but_toan", ngay=d("02-10"), dong=[bt("335", "112", 1_000_000, dt_no="KT1")]),
        e("but_toan", ngay=d("02-15"), dong=[bt("6358", "112", 300_000)]),
        e("ket_chuyen", tu=d("02-01"), den=d("02-28")),
    ]
    ky = {"tu": d("01-01"), "den": d("02-28"), "thang": ["2026-01", "2026-02"]}
    tay = {
        "so_du": {"112": 256_100_000, "3411": -200_000_000, "335": -2_300_000, "41111": -60_000_000, "4212": 6_200_000},
        "B02": {"23": 3_200_000, "24": 2_900_000, "26": 3_000_000, "50": -6_200_000},
        "B02_thang": {"2026-01": {"23": 2_900_000, "24": 2_900_000}, "2026-02": {"23": 300_000, "24": 0}},
        "B03": {"02": -1_000_000, "04": -2_600_000, "07": -300_000, "20": -3_900_000, "33": 200_000_000,
                "50": 196_100_000, "60": 60_000_000, "70": 256_100_000},
    }
    return {"ten": "F", "ky": ky, "su_kien": ev}, tay


def vi_du_khau_hao():
    """Ví dụ có số trong Thông tư 45/2013/TT-BTC, Phụ lục 2 (phương pháp đường thẳng): giá hóa đơn 119 triệu,
    chiết khấu 5 triệu, vận chuyển 3 triệu, lắp đặt chạy thử 3 triệu, nguyên giá 120 triệu, trích 10 năm,
    mức trích 1 triệu đồng một tháng, đưa vào sử dụng ngày 1/1."""
    ev = [
        e("so_du_dau", dong=[{"tk": "112", "ben": "N", "tien": 200_000_000}, {"tk": "41111", "ben": "C", "tien": 200_000_000}]),
        e("but_toan", ngay=d("01-01"), dong=[bt("211", "112", 119_000_000 - 5_000_000)]),
        e("but_toan", ngay=d("01-01"), dong=[bt("211", "112", 3_000_000)]),
        e("but_toan", ngay=d("01-01"), dong=[bt("211", "112", 3_000_000)]),
        e("tai_san", ma="TS1", kieu="fixed", nguyen_gia=120_000_000, so_thang=120, ngay_su_dung=d("01-01"), tk_chi_phi="6424", quy_tac="same_month"),
        e("khau_hao", thang="2026-01"), e("khau_hao", thang="2026-02"), e("khau_hao", thang="2026-03"),
    ]
    ky = {"tu": d("01-01"), "den": d("03-31"), "thang": ["2026-01", "2026-02", "2026-03"]}
    return {"ten": "TT45", "ky": ky, "su_kien": ev}, {"so_du": {"211": 120_000_000, "2141": -3_000_000, "6424": 3_000_000, "112": 80_000_000, "41111": -200_000_000}}


def so_voi_so_tay(kq, tay):
    """Trả về các chỗ tinh.py khác số tính tay."""
    khac = []
    du = kq["so_du"]
    for tk, v in tay["so_du"].items():
        co = sum(x for k, x in du.items() if k.startswith(tk))
        if co != v:
            khac.append(f"số dư {tk}: tính {co}, tay {v}")
    for tk in du:
        if not any(tk.startswith(t) for t in tay["so_du"]):
            khac.append(f"số dư {tk}: tính {du[tk]}, tay không có")
    for bao_cao in ("B01", "B02", "B03"):
        for ma, v in tay.get(bao_cao, {}).items():
            if kq[bao_cao][ma] != v:
                khac.append(f"{bao_cao} {ma}: tính {kq[bao_cao][ma]}, tay {v}")
    for thang, cac in tay.get("B02_thang", {}).items():
        for ma, v in cac.items():
            if kq["B02_thang"][thang][ma] != v:
                khac.append(f"B02 {thang} {ma}: tính {kq['B02_thang'][thang][ma]}, tay {v}")
    for ma, v in tay.get("01GTGT", {}).items():
        if kq["01GTGT"]["2026-01"][ma] != v:
            khac.append(f"01GTGT {ma}: tính {kq['01GTGT']['2026-01'][ma]}, tay {v}")
    for mh, v in tay.get("ton_kho", {}).items():
        if kq["ton_kho"][mh] != v:
            khac.append(f"tồn {mh}: tính {kq['ton_kho'][mh]}, tay {v}")
    return khac


def main():
    kiem = "--kiem" in sys.argv[1:]
    hong = False
    for bo, tay in (bo_a(), bo_b(), bo_c(), bo_d(), bo_e(), bo_f(), vi_du_khau_hao()):
        day_du = sinh.dong_goi(bo)
        khac = so_voi_so_tay(tinh.tinh(bo), tay)
        if khac:
            print(f"bộ {bo['ten']}: bảng tính khác số tính tay:", *khac, sep="\n  ")
            hong = True
            continue
        tep = GOC / bo["ten"] / "bo.json"
        chu = json.dumps(day_du, ensure_ascii=False, indent=1) + "\n"
        if kiem:
            if not tep.exists() or tep.read_text(encoding="utf-8") != chu:
                print(f"bộ {bo['ten']}: {tep} không khớp bản tính lại (đáp số bị sửa tay?)")
                hong = True
        else:
            tep.parent.mkdir(exist_ok=True)
            tep.write_text(chu, encoding="utf-8")
            print("đã ghi", tep)
    sys.exit(1 if hong else 0)


if __name__ == "__main__":
    main()
