import { useCallback, useEffect, useRef, useState } from "react";
import { api, errText } from "../api";
import { useApp } from "../store";
import { askConfirm } from "./Ask";

export const STOP_PLAN = "vab:stop-plan";
const EVERY = 10_000;

const clock = (s: number) => `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`;

export function StopBanner({ onServer, onStopNow, onStopped }: { onServer: boolean; onStopNow: () => void; onStopped: () => void }) {
  const { me } = useApp();
  const [lan, setLan] = useState(false);
  const [left, setLeft] = useState<number | null>(null);
  const [gone, setGone] = useState(false);
  const deadline = useRef<number | null>(null);
  const stopped = useRef(onStopped);
  stopped.current = onStopped;
  useEffect(() => { api.peek<{ lan?: boolean }>("/start/info").then((i) => setLan(i?.lan === true), () => setLan(false)); }, []);
  const tick = useCallback(() => {
    setLeft(deadline.current === null ? null : Math.max(0, Math.ceil((deadline.current - Date.now()) / 1000)));
  }, []);
  const poll = useCallback(async () => {
    try {
      const h = await api.peek<{ stop_in_seconds?: number | null }>("/health");
      deadline.current = typeof h?.stop_in_seconds === "number" ? Date.now() + h.stop_in_seconds * 1000 : null;
      setGone(false);
    } catch {
      if (deadline.current !== null && Date.now() >= deadline.current - EVERY - 5_000) {
        setGone(true);
        if (onServer) stopped.current();
      }
    }
    tick();
  }, [onServer, tick]);
  useEffect(() => {
    if (!lan) return;
    const now = () => void poll();
    now();
    const a = setInterval(now, EVERY);
    const b = setInterval(tick, 1000);
    window.addEventListener(STOP_PLAN, now);
    return () => { clearInterval(a); clearInterval(b); window.removeEventListener(STOP_PLAN, now); };
  }, [lan, poll, tick]);
  const cancel = async () => {
    try {
      await api.del("/system/shutdown/schedule");
      window.dispatchEvent(new Event(STOP_PLAN));
    } catch (e) {
      void askConfirm("Không hủy được lệnh dừng", errText(e), { ok: "Đóng" });
    }
  };
  if (gone) return <div className="newdata" role="alert">Máy chủ VAB đã dừng. Phần chưa cất chưa được ghi.</div>;
  if (left === null) return null;
  return (
    <div className="newdata" role="region" aria-label="Máy chủ sắp dừng">
      <span>{left > 0 ? <>Máy chủ VAB sẽ dừng sau <b role="timer">{clock(left)}</b>. Hãy cất phần đang nhập.</> : "Máy chủ VAB đang sao lưu và dừng…"}</span>
      {me.is_admin && onServer && left > 0 && (
        <>
          <button type="button" className="btn small" onClick={() => void cancel()}>Hủy dừng</button>
          <button type="button" className="btn small" onClick={onStopNow}>Dừng ngay</button>
        </>
      )}
    </div>
  );
}
