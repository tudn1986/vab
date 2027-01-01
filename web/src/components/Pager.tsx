export const PAGE_SIZES = [50, 100, 200];

export function Pager({ page, size, total, count, onPage, onSize }: {
  page: number;
  size: number;
  total: number;
  count: number;
  onPage: (p: number) => void;
  onSize: (s: number) => void;
}) {
  const pages = Math.max(1, Math.ceil(total / size));
  const from = count === 0 ? 0 : page * size + 1;
  const to = page * size + count;
  return (
    <div className="pager">
      <span>Tổng số: <b>{total.toLocaleString("vi-VN")}</b> bản ghi</span>
      <div className="spacer" />
      <label>Số bản ghi/trang
        <select value={size} onChange={(e) => onSize(Number(e.target.value))}>
          {PAGE_SIZES.map((s) => <option key={s} value={s}>{s}</option>)}
        </select>
      </label>
      <span className="pagerange">{from} - {to}</span>
      <button className="iconbtn" aria-label="Trang đầu" title="Trang đầu" disabled={page === 0} onClick={() => onPage(0)}>«</button>
      <button className="iconbtn" aria-label="Trang trước" title="Trang trước" disabled={page === 0} onClick={() => onPage(page - 1)}>‹</button>
      <span>Trang {page + 1}/{pages}</span>
      <button className="iconbtn" aria-label="Trang sau" title="Trang sau" disabled={page + 1 >= pages} onClick={() => onPage(page + 1)}>›</button>
      <button className="iconbtn" aria-label="Trang cuối" title="Trang cuối" disabled={page + 1 >= pages} onClick={() => onPage(pages - 1)}>»</button>
    </div>
  );
}
