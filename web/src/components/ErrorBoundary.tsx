import { Component, type ErrorInfo, type ReactNode } from "react";

interface Props {
  resetKey?: string;
  fallback: (error: Error, retry: () => void) => ReactNode;
  children: ReactNode;
}

export class ErrorBoundary extends Component<Props, { error: Error | null }> {
  state: { error: Error | null } = { error: null };
  static getDerivedStateFromError(e: unknown) { return { error: e instanceof Error ? e : new Error(String(e)) }; }
  componentDidCatch(e: unknown, info: ErrorInfo) { console.error("VAB: lỗi hiển thị", e, info.componentStack); }
  componentDidUpdate(prev: Props) { if (this.state.error && prev.resetKey !== this.props.resetKey) this.setState({ error: null }); }
  render() { return this.state.error ? this.props.fallback(this.state.error, () => this.setState({ error: null })) : this.props.children; }
}

const Detail = ({ error }: { error: Error }) => (
  <details className="small muted"><summary>Chi tiết để báo lỗi</summary><code>{error.message}</code></details>
);

export function PaneError({ error, name, recover, onRetry, onClose }: { error: Error; name: string; recover?: boolean; onRetry: () => void; onClose: () => void }) {
  return (
    <div className="crash" role="alert">
      <h2>Thẻ {name} gặp lỗi hiển thị</h2>
      <p>Các thẻ khác vẫn dùng được, phần đang nhập ở đó còn nguyên. Số liệu đã cất không bị ảnh hưởng.</p>
      {recover && <p>Phiếu này có phần chưa cất: bấm Thử lại, rồi bấm Khôi phục ở đầu phiếu để lấy lại phần vừa gõ.</p>}
      <div className="crashbtns">
        <button type="button" className="btn primary" onClick={onRetry}>Thử lại</button>
        <button type="button" className="btn" onClick={onClose}>Đóng thẻ</button>
      </div>
      <Detail error={error} />
    </div>
  );
}

export function RootError({ error }: { error: Error }) {
  return (
    <div className="crash" role="alert">
      <h2>VAB gặp lỗi hiển thị</h2>
      <p>Số liệu đã cất không bị ảnh hưởng. Tải lại trang để làm tiếp.</p>
      <div className="crashbtns"><button type="button" className="btn primary" onClick={() => location.reload()}>Tải lại trang</button></div>
      <Detail error={error} />
    </div>
  );
}
