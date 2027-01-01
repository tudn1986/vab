export function BrokenItems({ rows, what }: { rows: { item: string; error?: string }[]; what: string }) {
  const bad = [...new Map(rows.filter((r) => r.error).map((r) => [r.item, r.error])).entries()];
  if (!bad.length) return null;
  return (
    <div className="alert err" role="alert">
      <b>{bad.length} mặt hàng {what}, số liệu bên dưới chưa đủ:</b>
      <ul>{bad.slice(0, 10).map(([item, why]) => <li key={item}>{item}: {why}</li>)}{bad.length > 10 && <li>và {bad.length - 10} mặt hàng nữa</li>}</ul>
    </div>
  );
}
