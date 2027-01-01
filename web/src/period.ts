import { getPref, setPref, usePref } from "./prefs";
import { modern } from "./skin";

interface PeriodPref { one?: boolean }
export const onePeriod = (): boolean => getPref<PeriodPref>("period")?.one ?? !!modern();
export function useOnePeriod(): [boolean, () => void] {
  const p = usePref<PeriodPref>("period");
  const on = p?.one ?? !!modern();
  return [on, () => setPref("period", { one: !on })];
}
export const ONE_PERIOD_NOTE = "Một kỳ: đổi kỳ ở một báo cáo hoặc danh sách thì các báo cáo, danh sách mở sau dùng kỳ đó. Kỳ riêng: mỗi báo cáo nhớ kỳ của nó.";
