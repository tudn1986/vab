#!/usr/bin/env python3
"""Bộ sinh sổ ngẫu nhiên có hạt giống cố định (VAB-GOV-002).

Cùng hạt giống ra đúng cùng bộ sổ. Mọi tên, mã số, số tiền đều là giả.
Dùng: python3 sinh.py --so-bo 20 --hat 20261230 --ra <thư mục>
Mỗi bộ ghi thành một tệp JSON: sự kiện, các lời gọi API, kết quả bảng tính mong đợi.
"""
import argparse
import json
import random
from pathlib import Path

import chuyen
import tinh

NGAN = 1000  # mọi tiền hàng là bội của 1.000 để thuế 5%, 8%, 10% ra số nguyên


def tien(r, tu, den):
    return r.randrange(tu // NGAN, den // NGAN + 1) * NGAN


def bt(no, co, so, **k):
    return dict(no=no, co=co, tien=so, **k)


class Sinh:
    def __init__(s, hat):
        s.r = random.Random(hat)
        s.hat = hat
        s.su_kien = []
        s.ton = {"H1": 0, "H2": 0}
        s.phai_thu = {"KH1": 0, "KH2": 0}
        s.phai_tra = {"NCC1": 0, "NCC2": 0}
        s.vay = 0
        s.lai_trich = 0  # lãi vay đã trích trước chưa trả
        s.phi_trich = 0  # chi phí trích trước khác, ghi theo đối tượng để tách với lãi vay
        s.ban_ghi_no = []  # hóa đơn bán chịu còn trả lại được
        s.so_ban = 0

    def them(s, loai, **k):
        s.su_kien.append(dict(loai=loai, **k))

    def voucher(s, ngay, *dong):
        dong = list(dong)
        # Tách một dòng thành hai dòng cùng tài khoản không được làm đổi báo cáo.
        if len(dong) == 1 and s.r.random() < 0.15 and dong[0]["tien"] >= 2 * NGAN:
            d = dong[0]
            phan = tien(s.r, NGAN, d["tien"] - NGAN)
            dong = [dict(d, tien=phan), dict(d, tien=d["tien"] - phan)]
        s.them("but_toan", ngay=ngay, dong=dong)

    # ---------------------------------------------------------------- mở đầu
    def mo_dau(s):
        r = s.r
        for m, k in (("KH1", "customer"), ("KH2", "customer"), ("NCC1", "supplier"), ("NCC2", "supplier")):
            s.them("doi_tuong", ma=m, kieu=k)
        s.them("kho", ma="K1")
        for m in s.ton:
            s.them("mat_hang", ma=m, tk_kho="156", tk_gia_von="632")
        mat, nh = tien(r, 200_000_000, 900_000_000), tien(r, 2_000_000_000, 5_000_000_000)
        thu, tra, lai = tien(r, 0, 80_000_000), tien(r, 0, 60_000_000), tien(r, NGAN, 90_000_000)
        dong = [{"tk": "111", "ben": "N", "tien": mat}, {"tk": "112", "ben": "N", "tien": nh}, {"tk": "4211", "ben": "C", "tien": lai}]
        # Chỉ tiêu B01 mà nghiệp vụ trong tháng không tạo ra: tạm ứng, phải thu khác, tài sản thiếu, lương còn nợ,
        # thặng dư vốn, cổ phiếu ưu đãi.
        s.them("doi_tuong", ma="NVT", kieu="employee")
        khac = 0  # phần vốn 41111 phải bù thêm để số dư đầu cân
        for tk, ben, doi_tuong in (("141", "N", "NVT"), ("1388", "N", None), ("1381", "N", None),
                                   ("334", "C", "NVT"), ("4112", "C", None), ("41112", "C", None)):
            if r.random() < 0.4:
                so = tien(r, 1_000_000, 40_000_000)
                d = {"tk": tk, "ben": ben, "tien": so}
                if doi_tuong:
                    d["doi_tuong"] = doi_tuong
                dong.append(d)
                khac += so if ben == "N" else -so
        dong.append({"tk": "41111", "ben": "C", "tien": mat + nh + thu - tra - lai + khac})
        if thu:
            dong.append({"tk": "131", "ben": "N", "tien": thu, "doi_tuong": "KH1"})
            s.phai_thu["KH1"] = thu
        if tra:
            dong.append({"tk": "331", "ben": "C", "tien": tra, "doi_tuong": "NCC1"})
            s.phai_tra["NCC1"] = tra
        s.them("so_du_dau", dong=dong)

    def nhan_su(s):
        r = s.r
        s.co_luong = r.random() < 0.5
        if not s.co_luong:
            return
        for i in range(r.randint(1, 2)):
            luong = r.randrange(80, 451) * 100_000
            bao_hiem = r.randrange(54, min(luong, 45_000_000) // 100_000 + 1) * 100_000
            s.them("nhan_vien", ma=f"NV{i + 1}", luong=luong, luong_bao_hiem=bao_hiem,
                   phu_thuoc=["2026-01"] * r.choice([0, 0, 1, 2]), tk_chi_phi="6421")

    def tai_san(s):
        r = s.r
        s.co_tai_san = r.random() < 0.5
        if not s.co_tai_san:
            return
        ngay = f"2026-01-{r.randint(2, 20):02d}"
        ky = r.choice([36, 60, 120])
        # Không chia hết cho số tháng, để cách làm tròn mức tháng cũng được kiểm.
        nguyen_gia = r.randrange(900 * ky, 3000 * ky) * NGAN
        s.voucher(ngay, bt("211", "112", nguyen_gia))
        s.voucher(ngay, bt("1332", "112", nguyen_gia // 10))
        s.them("tai_san", ma="M1", kieu="fixed", nguyen_gia=nguyen_gia, so_thang=ky, ngay_su_dung=ngay,
               tk_chi_phi="6424", quy_tac=r.choice(["next_month", "same_month", "by_day"]))
        if r.random() < 0.5:
            gia = r.randrange(6000, 36000) * NGAN
            # Mua chịu để khỏi phải phân loại dòng tiền trả trực tiếp cho TK 242.
            s.voucher(ngay, bt("242", "331", gia, dt_co="NCC2"))
            s.phai_tra["NCC2"] += gia
            # Có kỳ phân bổ ngắn để sổ 2 hoặc 3 tháng đi tới kỳ cuối, nơi phần dư làm tròn dồn vào.
            s.them("tai_san", ma="CC1", kieu="prepaid", nguyen_gia=gia, so_thang=r.choice([2, 3, 12]), ngay_su_dung=ngay,
                   tk_chi_phi="6423", quy_tac="same_month")

    # ---------------------------------------------------------------- nghiệp vụ trong tháng
    def mua_hang(s, ngay):
        r = s.r
        dong = []
        for mh in r.sample(sorted(s.ton), r.randint(1, 2)):
            sl = r.randint(5, 100)
            dong.append({"mat_hang": mh, "sl": sl, "tien": sl * tien(r, 10_000, 500_000), "thue": r.choice(["10", "10", "8"])})
            s.ton[mh] += sl
        ncc = r.choice(sorted(s.phai_tra))
        tong = sum(d["tien"] + tinh.tien_thue_gtgt(d["tien"], d["thue"]) for d in dong)
        tt = r.choice(["credit", "credit", "bank", "cash"])
        if tt == "cash" and tong >= 5_000_000:
            tt = "bank"  # từ 5 triệu phải trả không dùng tiền mặt mới được khấu trừ thuế
        if tt == "credit":
            s.phai_tra[ncc] += tong
        s.them("mua_hang", ngay=ngay, doi_tuong=ncc, thanh_toan=tt, dong=dong)

    def mua_dich_vu(s, ngay):
        r = s.r
        so, thue = tien(r, 200_000, 30_000_000), r.choice(["10", "8", "KCT"])
        ncc = r.choice(sorted(s.phai_tra))
        tong = so + tinh.tien_thue_gtgt(so, thue)
        tt = r.choice(["credit", "bank", "cash"])
        if tt == "cash" and tong >= 5_000_000:
            tt = "bank"
        if tt == "credit":
            s.phai_tra[ncc] += tong
        s.them("mua_dich_vu", ngay=ngay, doi_tuong=ncc, thanh_toan=tt,
               dong=[{"tk": r.choice(["6427", "6417"]), "tien": so, "thue": thue}])

    def ban_hang(s, ngay):
        r = s.r
        co_hang = [m for m, sl in sorted(s.ton.items()) if sl > 0]
        dong = []
        if co_hang and r.random() < 0.75:
            thue = r.choice(["10", "10", "8"])
            for mh in r.sample(co_hang, r.randint(1, len(co_hang))):
                sl = s.ton[mh] if r.random() < 0.2 else r.randint(1, s.ton[mh])
                s.ton[mh] -= sl
                dong.append({"mat_hang": mh, "sl": sl, "tien": sl * tien(r, 20_000, 700_000), "thue": thue})
        else:
            dong.append({"tien": tien(r, 500_000, 90_000_000), "thue": r.choice(["10", "8", "5", "0", "KCT"])})
        kh = r.choice(sorted(s.phai_thu))
        tt = r.choice(["credit", "credit", "bank", "cash"])
        ma = None
        if tt == "credit":
            s.phai_thu[kh] += sum(d["tien"] + tinh.tien_thue_gtgt(d["tien"], d["thue"]) for d in dong)
            if dong[0].get("mat_hang"):
                s.so_ban += 1
                ma = f"ban{s.so_ban}"
                s.ban_ghi_no.append({"ma": ma, "kh": kh, "ngay": ngay, "dong": dong[0]})
        e = dict(doi_tuong=kh, thanh_toan=tt, dong=dong)
        if ma:
            e["ma"] = ma
        s.them("ban_hang", ngay=ngay, **e)

    def hang_tra_lai(s, ngay):
        r = s.r
        ung = [b for b in s.ban_ghi_no if b["ngay"] < ngay and b["dong"]["sl"] >= 2]
        if not ung:
            return
        b = r.choice(ung)
        g = b["dong"]
        sl = r.randint(1, g["sl"] // 2)
        don_gia = g["tien"] // g["sl"]
        so = sl * don_gia
        tong = so + tinh.tien_thue_gtgt(so, g["thue"])
        if s.phai_thu[b["kh"]] < tong:
            return
        s.phai_thu[b["kh"]] -= tong
        s.ton[g["mat_hang"]] += sl
        s.ban_ghi_no.remove(b)
        s.them("tra_lai_ban", ngay=ngay, goc=b["ma"], doi_tuong=b["kh"], thanh_toan="credit",
               dong=[{"mat_hang": g["mat_hang"], "sl": sl, "tien": so, "thue": g["thue"], "gia_von": sl * tien(r, 10_000, 400_000)}])

    def thu_tien(s, ngay):
        ung = [k for k, v in sorted(s.phai_thu.items()) if v > 0]
        if ung:
            kh = s.r.choice(ung)
            so = s.phai_thu[kh] if s.r.random() < 0.4 else s.r.randint(1, s.phai_thu[kh])
            s.phai_thu[kh] -= so
            s.voucher(ngay, bt(s.r.choice(["111", "112"]), "131", so, dt_co=kh))

    def tra_ncc(s, ngay):
        ung = [k for k, v in sorted(s.phai_tra.items()) if v > 0]
        if ung:
            ncc = s.r.choice(ung)
            so = s.phai_tra[ncc] if s.r.random() < 0.4 else s.r.randint(1, s.phai_tra[ncc])
            s.phai_tra[ncc] -= so
            s.voucher(ngay, bt("331", "112", so, dt_no=ncc))

    def vay_nhan(s, ngay):
        so = tien(s.r, 10_000_000, 500_000_000)
        s.vay += so
        s.voucher(ngay, bt("112", "3411", so))

    def vay_tra(s, ngay):
        if s.vay:
            so = s.vay if s.r.random() < 0.3 else s.r.randint(1, s.vay)
            s.vay -= so
            s.voucher(ngay, bt("3411", "112", so))

    def tra_lai(s, ngay):
        if s.vay:
            s.them("tra_lai_vay", ngay=ngay, co="112", tien=tien(s.r, 100_000, 4_000_000))

    def trich_lai(s, ngay):
        """Lãi vay trích trước rồi trả sau, có khi trả từng phần."""
        if s.lai_trich and s.r.random() < 0.6:
            so = s.lai_trich if s.r.random() < 0.5 else s.r.randint(1, s.lai_trich)
            s.lai_trich -= so
            s.them("tra_lai_da_trich", ngay=ngay, co=s.r.choice(["111", "112"]), tien=so)
        elif s.vay:
            so = tien(s.r, 100_000, 5_000_000)
            s.lai_trich += so
            s.them("trich_lai_vay", ngay=ngay, tien=so)

    def trich_phi(s, ngay):
        """Chi phí trích trước không phải lãi vay (kiểm toán, thuê), cùng tài khoản 335."""
        ncc = sorted(s.phai_tra)[0]
        if s.phi_trich and s.r.random() < 0.6:
            so = s.phi_trich if s.r.random() < 0.5 else s.r.randint(1, s.phi_trich)
            s.phi_trich -= so
            s.voucher(ngay, bt("335", "112", so, dt_no=ncc))
        else:
            so = tien(s.r, 500_000, 12_000_000)
            s.phi_trich += so
            s.voucher(ngay, bt("6427", "335", so, dt_co=ncc))

    def tien_khac(s, ngay):
        no, co, tu, den = s.r.choice([
            ("112", "515", 1_000, 2_000_000), ("112", "711", 100_000, 20_000_000),
            ("811", "112", 100_000, 8_000_000), ("6358", "112", 100_000, 6_000_000), ("111", "112", 1_000_000, 100_000_000), ("112", "41111", 10_000_000, 900_000_000)])
        s.voucher(ngay, bt(no, co, tien(s.r, tu, den)))

    def ung_truoc_cua_khach(s, ngay):
        kh = s.r.choice(sorted(s.phai_thu))
        so = tien(s.r, 1_000_000, 120_000_000)
        s.phai_thu[kh] -= so  # âm là khách đang trả trước
        s.voucher(ngay, bt(s.r.choice(["111", "112"]), "131", so, dt_co=kh))

    def ung_truoc_cho_ncc(s, ngay):
        ncc = s.r.choice(sorted(s.phai_tra))
        so = tien(s.r, 1_000_000, 90_000_000)
        s.phai_tra[ncc] -= so  # âm là đã trả trước người bán
        s.voucher(ngay, bt("331", "112", so, dt_no=ncc))

    def nop_qua_quy(s, ngay):
        """Nộp vào ngân hàng nhiều hơn số tiền mặt đang có: tiền mặt âm, VAB cảnh báo chứ không chặn."""
        so = tinh.So()
        for e in s.su_kien:
            tinh.ap_dung(so, e)
        du = max(tinh.du_cua(so.so_du("9999-12-31"), "111"), 0)
        s.voucher(ngay, bt("112", "111", du + tien(s.r, NGAN, 5_000_000)))

    def huy(s, ngay):
        s.them("nhap_roi_huy", ngay=ngay, dong=[bt("6427", "112", tien(s.r, 100_000, 9_000_000))])

    # ---------------------------------------------------------------- tháng
    def thang(s, thang, cuoi_ky=False):
        r = s.r
        dau, cuoi = f"{thang}-01", tinh.cuoi_thang(thang)
        viec = [(s.mua_hang, 0, 4), (s.mua_dich_vu, 1, 2), (s.ban_hang, 2, 5), (s.hang_tra_lai, 1, 1), (s.thu_tien, 3, 2),
                (s.tra_ncc, 3, 2), (s.vay_nhan, 1, 1), (s.vay_tra, 3, 1), (s.tra_lai, 3, 1), (s.trich_lai, 3, 2), (s.trich_phi, 3, 1), (s.tien_khac, 1, 3), (s.huy, 1, 1),
                (s.ung_truoc_cua_khach, 1, 1), (s.ung_truoc_cho_ncc, 1, 1)]
        chon = r.choices(viec, weights=[v[2] for v in viec], k=r.randint(6, 18))
        lich = sorted(((r.randint(1, 27), v[1], r.random(), i, v[0]) for i, v in enumerate(chon)))
        if thang != "2026-01":
            # Nộp thuế GTGT còn phải nộp của tháng trước.
            so = tinh.So()
            for e in s.su_kien:
                tinh.ap_dung(so, e)
            no_thue = -tinh.du_cua(so.so_du("9999-12-31"), "3331")
            if no_thue > 0:
                s.voucher(dau, bt("33311", "112", no_thue))
        for ngay, _, _, _, lam in lich:
            lam(f"{thang}-{ngay:02d}")
        if cuoi_ky and r.random() < 0.15:
            s.nop_qua_quy(f"{thang}-28")
        s.them("tinh_gia", den=cuoi)
        if s.co_tai_san:
            s.them("khau_hao", thang=thang)
        if s.co_luong:
            s.them("bang_luong", thang=thang)
            s.them("tra_luong", thang=thang, ngay=cuoi)
        s.them("khau_tru_thue", tu=dau, den=cuoi)
        s.them("ket_chuyen", tu=dau, den=cuoi)


def sinh_bo(hat):
    s = Sinh(hat)
    s.mo_dau()
    s.nhan_su()
    cac_thang = [f"2026-{m:02d}" for m in range(1, s.r.randint(1, 3) + 1)]
    s.tai_san()
    for t in cac_thang:
        s.thang(t, cuoi_ky=t == cac_thang[-1])
    ky = {"tu": "2026-01-01", "den": tinh.cuoi_thang(cac_thang[-1]), "thang": cac_thang}
    return {"ten": f"sinh-{hat}", "ky": ky, "su_kien": s.su_kien}


def dao_thu_tu(bo):
    """Cùng bộ sổ, nhập các chứng từ tổng hợp của mỗi tháng sau cùng và theo thứ tự ngược.

    Báo cáo lấy theo ngày hạch toán nên thứ tự nhập không được làm đổi số nào; bảng tính cho đúng kết quả cũ.
    """
    cuoi_thang_viec = {"tinh_gia", "khau_hao", "bang_luong", "tra_luong", "khau_tru_thue", "ket_chuyen"}
    ra, de_sau = [], []
    for e in bo["su_kien"]:
        if e["loai"] in ("but_toan", "nhap_roi_huy", "tra_lai_vay", "trich_lai_vay", "tra_lai_da_trich"):
            de_sau.append(e)
            continue
        if e["loai"] in cuoi_thang_viec:
            ra.extend(reversed(de_sau))
            de_sau = []
        ra.append(e)
    ra.extend(reversed(de_sau))
    return dict(bo, ten=bo["ten"] + "-dao", su_kien=ra)


def dong_goi(bo):
    """Thêm lời gọi API và kết quả mong đợi vào một bộ sổ."""
    buoc = chuyen.thanh_buoc(bo)
    return dict(bo, buoc=buoc, mong_doi=tinh.tinh(bo))


def main():
    a = argparse.ArgumentParser()
    a.add_argument("--so-bo", type=int, default=20)
    a.add_argument("--hat", type=int, default=20261230)
    a.add_argument("--ra", required=True)
    o = a.parse_args()
    ra = Path(o.ra)
    ra.mkdir(parents=True, exist_ok=True)
    ghi = lambda bo: (ra / f"{bo['ten']}.json").write_text(json.dumps(dong_goi(bo), ensure_ascii=False), encoding="utf-8")
    so_dao = 0
    for i in range(o.so_bo):
        ghi(sinh_bo(o.hat + i))
        if i % 5 == 0:  # cứ 5 bộ thì nhập lại một bộ theo thứ tự khác
            ghi(dao_thu_tu(sinh_bo(o.hat + i)))
            so_dao += 1
    print(f"đã sinh {o.so_bo} bộ sổ (và {so_dao} bản nhập đảo thứ tự), hạt giống {o.hat} đến {o.hat + o.so_bo - 1}, ở {ra}")


if __name__ == "__main__":
    main()
