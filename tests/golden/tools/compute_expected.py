#!/usr/bin/env python3
"""Tinh ket qua ky vong cho bo du lieu vang, DOC LAP voi VAB.

Chi dung thu vien chuan Python. Khong goi, khong doc gi tu ma nguon VAB.
Dung: python compute_expected.py <thu muc bo, vi du tests/golden/A>
Day la CONG CU HO TRO KTT doi chieu. Ket qua phai duoc KTT soat bang bang tinh rieng
truoc khi ky. Tep expected/ chi co gia tri sau khi co bien ban ky.
"""
import csv
import sys
from collections import defaultdict
from pathlib import Path


def rows(p):
    with open(p, encoding="utf-8", newline="") as f:
        return list(csv.DictReader(f))


def main(root):
    root = Path(root)
    acc = {r["account"]: r for r in rows(root / "input/accounts.csv")}
    opening = rows(root / "input/opening.csv")
    vouchers = rows(root / "input/vouchers.csv")

    # 1. Moi chung tu phai can Nợ = Có
    per_v = defaultdict(lambda: [0, 0])
    for r in vouchers:
        per_v[r["voucher_no"]][0] += int(r["debit"])
        per_v[r["voucher_no"]][1] += int(r["credit"])
    bad = {k: v for k, v in per_v.items() if v[0] != v[1]}
    assert not bad, f"Chung tu lech: {bad}"
    assert sum(int(r["debit"]) for r in opening) == sum(int(r["credit"]) for r in opening), "So du dau ky lech"
    for r in opening + vouchers:
        assert r["account"] in acc, f"Tai khoan khong co trong danh muc: {r['account']}"

    # 2. So du theo tai khoan: dau ky, phat sinh, cuoi ky (so nguyen dong)
    op = defaultdict(lambda: [0, 0])
    mv = defaultdict(lambda: [0, 0])
    for r in opening:
        op[r["account"]][0] += int(r["debit"])
        op[r["account"]][1] += int(r["credit"])
    for r in vouchers:
        mv[r["account"]][0] += int(r["debit"])
        mv[r["account"]][1] += int(r["credit"])

    out = root / "expected"
    out.mkdir(exist_ok=True)
    tb = []
    for a in sorted(acc):
        od, oc = op[a]
        md, mc = mv[a]
        net = (od - oc) + (md - mc)
        tb.append([a, acc[a]["name"], od, oc, md, mc, net if net > 0 else 0, -net if net < 0 else 0])
    with open(out / "trial_balance.csv", "w", encoding="utf-8", newline="") as f:
        w = csv.writer(f)
        w.writerow(["account", "name", "open_debit", "open_credit", "move_debit", "move_credit", "close_debit", "close_credit"])
        w.writerows(tb)
    assert sum(r[2] for r in tb) == sum(r[3] for r in tb)
    assert sum(r[4] for r in tb) == sum(r[5] for r in tb)
    assert sum(r[6] for r in tb) == sum(r[7] for r in tb), "Bang can doi so phat sinh cuoi ky lech"

    # 3. Cong no theo doi tuong (so du dau + phat sinh)
    pb = defaultdict(int)  # >0 Nợ, <0 Có
    for r in opening:
        if r["party"]:
            pb[(r["account"], r["party"])] += int(r["debit"]) - int(r["credit"])
    for r in vouchers:
        if r["party"]:
            pb[(r["account"], r["party"])] += int(r["debit"]) - int(r["credit"])
    with open(out / "party_balances.csv", "w", encoding="utf-8", newline="") as f:
        w = csv.writer(f)
        w.writerow(["account", "party", "close_debit", "close_credit"])
        for (a, p), v in sorted(pb.items()):
            w.writerow([a, p, v if v > 0 else 0, -v if v < 0 else 0])

    # 4. Ket qua kinh doanh tu cac tai khoan loai 5-8 truoc ket chuyen (phat sinh cua chung tu khong phai closing)
    pre = defaultdict(int)
    for r in vouchers:
        if r["kind"] != "closing":
            pre[r["account"]] += int(r["debit"]) - int(r["credit"])
    revenue = -pre["511"]
    cogs = pre["632"]
    selling = pre["641"]
    admin = pre["642"]
    profit = revenue - cogs - selling - admin

    # 5. Thue GTGT thang 01/2026
    vat_in = pre["133"] + 0  # phat sinh Nợ 133 truoc khau tru (chung tu khong phai closing)
    # pre["133"] da bao gom but toan khau tru (Có 12tr) vi kind = vat_offset; tach rieng:
    vat_in_gross = sum(int(r["debit"]) for r in vouchers if r["account"] == "133")
    vat_out_gross = sum(int(r["credit"]) for r in vouchers if r["account"] == "3331")
    offset = sum(int(r["debit"]) for r in vouchers if r["account"] == "3331")
    assert offset == min(vat_in_gross, vat_out_gross)
    payable = vat_out_gross - offset
    carry = vat_in_gross - offset

    # 6. Tong tai san / nguon von sau ket chuyen (tu so du cuoi ky)
    t = {r[0]: r for r in tb}
    assets = sum(t[a][6] - t[a][7] for a in ("111", "112", "131", "133", "156"))
    liabilities = sum(t[a][7] - t[a][6] for a in ("331", "3331"))
    equity = sum(t[a][7] - t[a][6] for a in ("411", "421"))
    assert assets == liabilities + equity, "Bang can doi ke toan lech"

    with open(out / "summary.csv", "w", encoding="utf-8", newline="") as f:
        w = csv.writer(f)
        w.writerow(["item", "value_vnd", "how"])
        w.writerow(["Doanh thu 511", revenue, "Co 511 phat sinh tru cac but toan ket chuyen"])
        w.writerow(["Gia von 632", cogs, "Nợ 632"])
        w.writerow(["Chi phi ban hang 641", selling, "Nợ 641"])
        w.writerow(["Chi phi quan ly 642", admin, "Nợ 642"])
        w.writerow(["Loi nhuan truoc thue", profit, "511 - 632 - 641 - 642"])
        w.writerow(["GTGT dau ra", vat_out_gross, "Co 3331 phat sinh"])
        w.writerow(["GTGT dau vao", vat_in_gross, "Nợ 133 phat sinh"])
        w.writerow(["GTGT phai nop", payable, "dau ra - so khau tru"])
        w.writerow(["GTGT con duoc khau tru ky sau", carry, "dau vao - so khau tru"])
        w.writerow(["Tong tai san", assets, "111+112+131+133+156 cuoi ky"])
        w.writerow(["No phai tra", liabilities, "331+3331 cuoi ky"])
        w.writerow(["Von chu so huu", equity, "411+421 cuoi ky"])
    print("OK", {"profit": profit, "vat_payable": payable, "assets": assets})


if __name__ == "__main__":
    main(sys.argv[1])
