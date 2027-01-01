export const AUDIT_KIND: Record<string, string> = {
  voucher_created: "Lập chứng từ", voucher_updated: "Sửa chứng từ", voucher_deleted: "Xóa nháp", voucher_no_changed: "Đổi số chứng từ",
  voucher_submit: "Gửi duyệt", voucher_return: "Trả lại", voucher_approve: "Duyệt", voucher_post: "Ghi sổ", voucher_self_post: "Cất và ghi sổ",
  voucher_unposted: "Bỏ ghi", voucher_unpost: "Bỏ ghi", voucher_cancelled: "Hủy chứng từ", voucher_copied: "Lập bằng sao chép", voucher_converted: "Chuyển chứng từ đã đảo sang đã hủy",
  voucher_reversed: "Lập bút toán đảo (cách cũ)", voucher_reverse: "Lập bút toán đảo (cách cũ)",
  trade_edited: "Sửa chứng từ mua bán", trade_cancelled: "Hủy chứng từ mua bán", trade_adjust_cancelled: "Hủy trả lại, giảm giá",
  gdt_account_saved: "Lưu tài khoản Cổng thuế", gdt_account_removed: "Xóa tài khoản Cổng thuế đã lưu", gdt_account_used: "Đăng nhập Cổng bằng tài khoản đã lưu",
  gdt_account_paused: "Tạm ngừng dùng tài khoản Cổng đã lưu",
  rate_set: "Nhập tỷ giá", rate_deleted: "Xóa tỷ giá", bank_stmt_balance: "Nhập số dư sao kê", einv_skipped: "Bỏ qua hóa đơn", einv_unskipped: "Bỏ đánh dấu bỏ qua hóa đơn",
  account_object_split: "Chia số dư tài khoản cho đối tượng",
  login: "Đăng nhập", logout: "Đăng xuất", login_failed: "Đăng nhập sai",
};
export const auditDetail = (d: string) => d.replace(/\s*\|\s*sha256:[0-9a-f]{64}$/, "");
