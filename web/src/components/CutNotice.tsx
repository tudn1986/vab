export function CutNotice({ shown, total }: { shown: number; total: number | null | undefined }) {
  if (total == null || total <= shown) return null;
  return (
    <div className="alert warn" role="status">
      Chỉ hiện {shown.toLocaleString("vi-VN")} dòng trong tổng {total.toLocaleString("vi-VN")} dòng, nên số cộng chưa đủ. Chọn khoảng ngày ngắn hơn hoặc lọc bớt.
    </div>
  );
}
