#!/usr/bin/env python3
"""Cài lỗi có chủ ý vào VAB trên bản thử để đo độ nhạy của bộ kiểm số liệu (VAB-GOV-002).

Mỗi lần sửa một chỗ trong mã hoặc gói quy tắc, chạy bộ số liệu chuẩn và 20 bộ sinh, đòi bộ kiểm báo đỏ,
rồi trả tệp về như cũ. Chạy trên bản chép của kho mã, không chạy khi đang có thay đổi chưa ghi.
Bản dựng có lỗi cài nằm riêng ở target/cai-loi: dùng chung thư mục dựng với bản chép khác thì cargo có thể
lấy nhầm tệp đã cài lỗi làm bản thường. Dựng lần đầu vì thế lâu hơn.
Dùng: python3 tests/golden/cai_loi.py
"""
import os
import signal
import subprocess
import sys
import tempfile
from pathlib import Path

GOC = Path(__file__).resolve().parents[2]
GOI = "crates/vab-catalog/data/tt99_package.json"

LOI = [
    ("Giá vốn làm tròn xuống", "crates/vab-domain/src/costing.rs", "RoundingStrategy::MidpointAwayFromZero", "RoundingStrategy::ToZero"),
    ("Khấu hao chia dư một tháng", "crates/vab-domain/src/amortization.rs", "let monthly = base / i64::from(life_months);", "let monthly = base / i64::from(life_months + 1);"),
    ("Kỳ phân bổ cuối bỏ phần dư", "crates/vab-domain/src/amortization.rs", "base - each * i64::from(months - 1)", "each"),
    ("Kỳ cuối khấu hao theo ngày lấy đủ mức tháng", "crates/vab-domain/src/amortization.rs", "self.base - self.lead - monthly * i64::from(self.months - 2)", "monthly"),
    ("B01 mã 135 bỏ sót tạm ứng", GOI, "- DuNoChiTietDH(1388) + DuNoChiTiet(141)", "- DuNoChiTietDH(1388)"),
    ("B01 mã 131 bù trừ công nợ giữa các khách", GOI, "\"DuNoChiTiet(131) - DuNoChiTietDH(131)\"", "\"DuNo(131) - DuNoChiTietDH(131)\""),
    ("Giảm trừ người phụ thuộc theo mức cũ", "crates/vab-domain/src/payroll.rs", "{ 4_400_000 } else { 6_200_000 }", "{ 4_400_000 } else { 4_400_000 }"),
    ("BHYT người lao động 1% thay 1,5%", "crates/vab-domain/src/payroll.rs", "bhyt_bp: 150,", "bhyt_bp: 100,"),
    ("Tờ khai bỏ doanh số thuế suất 8%", "crates/vab-reports/src/gtgt01.rs", "o32 += r.output_base;", "if code != \"8\" { o32 += r.output_base; }"),
    ("B01 mã 315 lấy nhầm TK 338", GOI, "\"DuCoChiTiet(334)\"", "\"DuCoChiTiet(338)\""),
    ("B02 mã 25 lấy nhầm TK 642", GOI, "PsNo(641, doi_ung_tru: 911) - PsCo(641, doi_ung_tru: 911)", "PsNo(642, doi_ung_tru: 911) - PsCo(642, doi_ung_tru: 911)"),
    ("B03 mã 01 bỏ sót thuế GTGT thu ngay", GOI, "PsNo(TIEN, doi_ung: 131|511|512|3331) - PsCo(TIEN, doi_ung: 131|521)", "PsNo(TIEN, doi_ung: 131|511|512) - PsCo(TIEN, doi_ung: 131|521)"),
    ("B02 mã 24 lấy cả chi phí tài chính khác", GOI, "\"PsNo(CPDV, doi_ung_tru: 635|911) - PsCo(CPDV, doi_ung_tru: 635|911)", "\"PsNo(635, doi_ung_tru: 635|911) - PsCo(CPDV, doi_ung_tru: 635|911)"),
    ("Kết chuyển lãi vào 4211 thay 4212", GOI, "\"retained\": \"4212\"", "\"retained\": \"4211\""),
    ("Thuế đầu ra ghi vào TK thuế nhập khẩu", "crates/vab-store-sqlite/src/trade/plan.rs", "\"33311\",", "\"33312\","),
]


def chay(thu_muc):
    lenh = ["cargo", "test", "--locked", "-p", "vab-testkit", "--test", "it", "--", "golden_a::gov_002", "--nocapture"]
    moi_truong = {**os.environ, "VAB_GOLDEN_DIR": thu_muc, "CARGO_TARGET_DIR": str(GOC / "target" / "cai-loi")}
    return subprocess.run(lenh, cwd=GOC, env=moi_truong, capture_output=True, text=True)


def main():
    # Bị dừng giữa chừng vẫn phải chạy khối finally để trả tệp về như cũ.
    signal.signal(signal.SIGTERM, lambda *_: sys.exit(130))
    with tempfile.TemporaryDirectory() as ra:
        subprocess.run([sys.executable, "-B", str(GOC / "tests/golden/tools/sinh.py"), "--so-bo", "20", "--ra", ra], check=True)
        nen = chay(ra)
        if nen.returncode != 0:
            print(nen.stdout[-3000:], nen.stderr[-3000:])
            sys.exit("Bản chưa cài lỗi đã đỏ: không đo được.")
        print("Bản chưa cài lỗi: đạt.")
        lot = 0
        for so, (ten, tep, cu, moi) in enumerate(LOI, 1):
            duong = GOC / tep
            goc = duong.read_bytes()
            chu = goc.decode("utf-8")
            if cu not in chu:
                sys.exit(f"Lỗi {so}: không thấy chỗ cần sửa trong {tep}")
            try:
                duong.write_bytes(chu.replace(cu, moi, 1).encode("utf-8"))
                k = chay(ra)
            finally:
                duong.write_bytes(goc)
            if "error[" in k.stderr or "could not compile" in k.stderr:
                sys.exit(f"Lỗi {so}: bản cài lỗi không biên dịch được\n{k.stderr[-3000:]}")
            bat = k.returncode != 0
            lot += not bat
            ra_chu = (k.stdout + k.stderr).splitlines()
            dau = next((d for d in ra_chu if ": VAB " in d), "")
            so_lech = next((d.split()[0] for d in ra_chu if "chỗ lệch ngoài danh sách đã biết" in d), "0")
            print(f"{so:2}. {'BẮT ĐƯỢC' if bat else 'LỌT LƯỚI'}  {ten} ({tep}): {so_lech} chỗ lệch mới, ví dụ {dau[:150]}", flush=True)
        print(f"Bắt được {len(LOI) - lot}/{len(LOI)} lỗi cài.")
        sys.exit(1 if lot else 0)


if __name__ == "__main__":
    main()
