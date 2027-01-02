import { ApiError } from "../api";

export function softEmpty<T>(empty: T) {
  return (e: unknown): T => { if (e instanceof ApiError && (e.status === 403 || e.status === 404)) return empty; throw e; };
}

export function LoadErr({ what, error, onRetry }: { what: string; error: string; onRetry: () => void }) {
  if (!error) return null;
  return (
    <div className="alert err loaderr" role="alert">
      <span>Không tải được {what}: {error} Danh sách và ô chọn có thể đang thiếu.</span>
      <button type="button" className="btn small" onClick={onRetry}>Thử lại</button>
    </div>
  );
}
