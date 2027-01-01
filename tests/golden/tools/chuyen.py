#!/usr/bin/env python3
"""Đổi sự kiện của một bộ sổ thành các lời gọi API VAB để `golden_a.rs` nhập vào.

Phần này chỉ dựng yêu cầu; không tính số mong đợi (việc đó ở tinh.py).
Chuỗi "{{tk:111}}" là mã nội bộ của tài khoản, "{{id:ten}}" là mã lấy được từ một bước trước.
"""
import tinh

API = "/api/v1"
SERI = {"mua": "C26TAA", "ban": "C26TBB"}


def buoc(goi, duong, than=None, lay=None, kiem=None):
    b = {"m": goi, "p": API + duong}
    if than is not None:
        b["b"] = than
    if lay:
        b["lay"] = lay
    if kiem:
        b["kiem"] = kiem
    return b


def loai_chung_tu(dong):
    no, co = dong[0]["no"], dong[0]["co"]
    if co.startswith("111"):
        return "PC"
    if no.startswith("111"):
        return "PT"
    if co.startswith("112"):
        return "BN"
    if no.startswith("112"):
        return "BC"
    return "PKT"


def chung_tu(ngay, dong):
    lines = []
    for d in dong:
        ln = {"debit_code": d["no"], "credit_code": d["co"], "amount": d["tien"]}
        if d.get("dt_no"):
            ln["debit_object"] = "{{id:%s}}" % d["dt_no"]
        if d.get("dt_co"):
            ln["credit_object"] = "{{id:%s}}" % d["dt_co"]
        lines.append(ln)
    return {"voucher_type": loai_chung_tu(dong), "voucher_date": ngay, "posting_date": ngay, "memo": "bộ số liệu", "lines": lines}


class Chuyen:
    def __init__(s):
        s.buoc = []
        s.dem = 0
        s.hoa_don = {}  # số sự kiện bán -> hóa đơn, cho hàng trả lại
        s.so_hd = {"mua": 0, "ban": 0}
        s.luong = {}

    def ten(s, goc):
        s.dem += 1
        return f"{goc}{s.dem}"

    def hoa_don_moi(s, chieu, ngay):
        s.so_hd[chieu] += 1
        return {"form_no": "1", "series": SERI[chieu], "number": str(s.so_hd[chieu]), "date": ngay}

    def them(s, e):
        loai, ngay, t = e["loai"], e.get("ngay"), s.buoc
        if loai == "doi_tuong":
            t.append(buoc("POST", "/objects", {"code": e["ma"], "name": "Đối tượng " + e["ma"], "kind": e["kieu"], "tax_code": "0309876543"}, lay={e["ma"]: "id"}))
        elif loai == "kho":
            t.append(buoc("POST", "/stock/warehouses", {"code": e["ma"], "name": "Kho " + e["ma"]}))
        elif loai == "mat_hang":
            t.append(buoc("POST", "/stock/items", {"code": e["ma"], "name": "Hàng " + e["ma"], "unit": "cái", "method": "moving_average", "inventory_account": e["tk_kho"], "cogs_account": e["tk_gia_von"]}))
        elif loai == "so_du_dau":
            lines = []
            for d in e["dong"]:
                ln = {"account": "{{tk:%s}}" % d["tk"], "side": "D" if d["ben"] == "N" else "C", "amount": d["tien"]}
                if d.get("doi_tuong"):
                    ln["object_id"] = "{{id:%s}}" % d["doi_tuong"]
                lines.append(ln)
            t.append(buoc("POST", "/opening", {"lines": lines, "replace": "all", "reason": "đầu kỳ"}))
        elif loai == "tk_tuong_duong_tien":
            t.append(buoc("PUT", "/catalog/ext/account/" + e["tk"], {"data": {"term_class": "cash_eq"}}))
        elif loai == "but_toan":
            t.append(buoc("POST", "/vouchers/save-and-post", chung_tu(ngay, e["dong"])))
        elif loai == "nhap_roi_huy":
            ten = s.ten("huy")
            t.append(buoc("POST", "/vouchers/save-and-post", chung_tu(ngay, e["dong"]), lay={ten: "voucher.id"}))
            t.append(buoc("POST", "/vouchers/{{id:%s}}/actions/cancel" % ten, {"reason": "nhập nhầm"}))
        elif loai in ("mua_hang", "mua_dich_vu", "ban_hang"):
            chieu = "ban" if loai == "ban_hang" else "mua"
            lines = []
            for d in e["dong"]:
                ln = {"amount": d["tien"], "vat_code": d["thue"]}
                if d.get("mat_hang"):
                    ln.update(item=d["mat_hang"], warehouse="K1", qty=str(d["sl"]))
                else:
                    ln["description"] = "Dịch vụ"
                    if d.get("tk"):
                        ln["account"] = d["tk"]
                lines.append(ln)
            hd = s.hoa_don_moi(chieu, ngay)
            if e.get("ma"):
                s.hoa_don[e["ma"]] = hd
            duong = "/trade/sales" if loai == "ban_hang" else "/trade/purchases"
            t.append(buoc("POST", duong, {"date": ngay, "partner": e["doi_tuong"], "settlement": e["thanh_toan"], "invoice": hd, "lines": lines}))
        elif loai == "tra_lai_ban":
            lines = []
            for d in e["dong"]:
                ln = {"description": "Hàng bán trả lại", "amount": d["tien"], "vat_code": d["thue"]}
                if d.get("mat_hang"):
                    ln.update(item=d["mat_hang"], warehouse="K1", qty=str(d["sl"]), cost=d["gia_von"])
                lines.append(ln)
            t.append(buoc("POST", "/trade/adjustments", {"date": ngay, "kind": "sale_return", "partner": e["doi_tuong"], "settlement": e["thanh_toan"], "memo": "", "original_invoice": s.hoa_don[e["goc"]], "lines": lines}))
        elif loai == "tinh_gia":
            t.append(buoc("POST", "/stock/costing", {"to": e["den"]}))
        elif loai == "khau_tru_thue":
            # Không có thuế để khấu trừ thì VAB từ chối lập chứng từ 0 đồng, nên chỉ gọi khi bảng tính có số.
            if e.get("so_tien", 1):
                t.append(buoc("POST", "/vat/offset", {"from": e["tu"], "to": e["den"]}))
        elif loai == "tai_san":
            fixed = e["kieu"] == "fixed"
            t.append(buoc("POST", "/assets", {"code": e["ma"], "name": "Tài sản " + e["ma"], "kind": e["kieu"], "cost_account": "211" if fixed else "", "credit_account": "2141" if fixed else "242", "expense_account": e["tk_chi_phi"], "cost": e["nguyen_gia"], "life_months": e["so_thang"], "in_service": e["ngay_su_dung"], "start_rule": e.get("quy_tac", "next_month")}))
        elif loai == "khau_hao":
            if e.get("co_so", True):
                t.append(buoc("POST", "/assets/runs", {"month": e["thang"]}))
        elif loai == "nhan_vien":
            ten = e["ma"]
            t.append(buoc("POST", "/payroll/employees", {"code": e["ma"], "name": "Nhân viên " + e["ma"], "group": "admin", "base_salary": e["luong"], "insurance_salary": e["luong_bao_hiem"], "insured": True, "unemployment": True, "start_date": "2026-01-01", "tax_code": "80000%05d" % (s.dem + 1)}, lay={ten: "id"}))
            s.dem += 1
            for i, tu in enumerate(e.get("phu_thuoc", [])):
                t.append(buoc("POST", "/payroll/employees/{{id:%s}}/dependents" % ten, {"name": f"Con {i + 1}", "from_month": tu, "relation": "con", "birth_date": "2018-01-01"}))
        elif loai == "bang_luong":
            ten = "bl" + e["thang"]
            s.luong[e["thang"]] = ten
            t.append(buoc("POST", "/payroll/runs", {"month": e["thang"], "note": ""}, lay={ten: "id"}, kiem={"loai": "bang_luong", "thang": e["thang"]}))
            t.append(buoc("POST", "/payroll/runs/{{id:%s}}/post" % ten, {}))
        elif loai == "tra_luong":
            t.append(buoc("POST", "/payroll/runs/{{id:%s}}/pay" % s.luong[e["thang"]], {"date": ngay, "account": "112"}))
        elif loai == "ket_chuyen":
            if not e.get("co_so", True):
                return  # tháng không có doanh thu, chi phí: VAB báo không có số liệu cần kết chuyển
            kiem_b02 = {"loai": "b02_truoc_ket_chuyen", "tu": e["tu"], "den": e["den"]}
            t.append(buoc("POST", "/closing", {"from": e["tu"], "to": e["den"]}, kiem=kiem_b02))
        elif loai == "ty_gia":
            t.append(buoc("PUT", "/exchange-rates", {"currency": e["ngoai_te"], "date": ngay, "rate": str(e["ty_gia"])}))
        elif loai == "thu_ngoai_te":
            than = chung_tu(ngay, [{"no": e["no"], "co": e["co"], "tien": 0}])
            than["currency"] = e["ngoai_te"]
            than["lines"] = [{"debit_code": e["no"], "credit_code": e["co"], "original": e["nguyen_te"]}]
            t.append(buoc("POST", "/vouchers/save-and-post", than))
        elif loai == "danh_gia_lai":
            t.append(buoc("POST", "/closing/fx-revaluation", {"date": ngay}))
        elif loai == "khe_uoc":
            t.append(buoc("POST", "/loan-contracts", {"code": e["ma"], "name": "Vay " + e["ma"], "lender_code": e["ben_cho_vay"], "amount": e["so_tien"], "rate": str(e["lai_suat"]), "start_date": e["ngay_vay"], "maturity_date": e["dao_han"]}, lay={e["ma"]: "id"}))
        elif loai == "giai_ngan":
            t.append(buoc("POST", "/loan-contracts/{{id:%s}}/vouchers" % e["khe_uoc"], {"kind": "draw", "date": ngay, "cash_account": "112", "principal": e["tien"]}))
        elif loai == "tinh_lai":
            t.append(buoc("POST", "/loan-interest", {"from": e["tu"], "to": e["den"], "contracts": [{"contract_id": "{{id:%s}}" % ma} for ma in e["khe_uoc"]]}))
        elif loai == "tra_lai_vay":
            t.append(buoc("POST", "/vouchers/save-and-post", chung_tu(ngay, [{"no": "6351", "co": e["co"], "tien": e["tien"]}])))
        elif loai == "trich_lai_vay":
            t.append(buoc("POST", "/vouchers/save-and-post", chung_tu(ngay, [{"no": "6351", "co": "335", "tien": e["tien"]}])))
        elif loai == "tra_lai_da_trich":
            t.append(buoc("POST", "/vouchers/save-and-post", chung_tu(ngay, [{"no": "335", "co": e["co"], "tien": e["tien"]}])))
        elif loai == "quyet_toan_tam_ung":
            than = {"date": ngay, "employee": "{{id:%s}}" % e["nhan_vien"], "items": [], "lines": [{"debit_account": d["no"], "amount": d["tien"]} for d in e["dong"]]}
            if e.get("hoan_lai"):
                than["difference"] = {"method": "bank", "account": "112"}
            t.append(buoc("POST", "/advances/settlements", than))
        else:
            raise ValueError(f"sự kiện lạ: {loai}")


def danh_dau_viec_rong(bo):
    """Bỏ lời gọi VAB sẽ từ chối vì không có gì để ghi (khấu trừ thuế 0 đồng, tháng chưa có tài sản phải trích)."""
    s = tinh.So()
    for e in bo["su_kien"]:
        truoc = len(s.but_toan)
        tinh.ap_dung(s, e)
        if e["loai"] == "khau_tru_thue":
            e["so_tien"] = s.khau_tru[-1][1]
        if e["loai"] in ("khau_hao", "ket_chuyen"):
            e["co_so"] = len(s.but_toan) > truoc


def thanh_buoc(bo):
    danh_dau_viec_rong(bo)
    c = Chuyen()
    for e in bo["su_kien"]:
        c.them(e)
    return c.buoc
