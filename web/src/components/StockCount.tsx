const MOVE: Record<string, string> = { opening: "Tồn đầu", receipt: "Nhập kho", issue: "Xuất kho", transfer_out: "Chuyển đi", transfer_in: "Chuyển đến" };

export function moveLabel(kind: string, memo: string | null | undefined, mv?: { adjust_of?: number | null; transit_of?: number | null }): string {
  if (mv?.adjust_of) return "Điều chỉnh giá trị";
  if (mv?.transit_of) return "Xuất hàng đi đường";
  const m = (memo ?? "").toLowerCase();
  if (kind === "receipt" && m.includes("hàng bán bị trả lại")) return "Nhập hàng bán trả lại";
  if (kind === "issue" && m.includes("trả lại người bán")) return "Xuất trả lại người bán";
  if (kind === "receipt" && m.startsWith("kiểm kê thừa")) return "Nhập kiểm kê thừa";
  if (kind === "issue" && m.startsWith("kiểm kê thiếu")) return "Xuất kiểm kê thiếu";
  return MOVE[kind] ?? kind;
}
