import { useEffect, useState } from "react";
import { api } from "../api";
import type { DraftRow } from "../ai";

export function AiBacklink({ voucherId }: { voucherId: string }) {
  const [d, setD] = useState<DraftRow | null>(null);
  useEffect(() => {
    let live = true;
    api.get<{ draft: DraftRow | null }>(`/ai/drafts/by-voucher/${voucherId}`).then((r) => live && setD(r.draft), () => undefined);
    return () => { live = false; };
  }, [voucherId]);
  if (!d) return null;
  return (
    <div className="alert" data-testid="ai-backlink">
      Do Trợ lý AI lập theo yêu cầu của {d.username} (cuộc trò chuyện số {d.conversation_id}{d.skill ? `, kỹ năng ${d.skill}` : ""}). Kiểm tra kỹ trước khi duyệt.
    </div>
  );
}
