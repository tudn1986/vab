import { Icon } from "./Icons";
import { topicForModule } from "../help/content";
import { useId } from "react";

export interface FlowNode { id: string; label: string; icon: string; col: number; row: number; onClick?: () => void; tone?: "doc" | "book" | "end" }
export interface FlowLink { label: string; onClick: () => void }

const W = 150, H = 92, GX = 70, GY = 46, PAD = 24;

export function ProcessFlow({ title, nodes, edges, links }: { title: string; nodes: FlowNode[]; edges: [string, string][]; links?: FlowLink[] }) {
  const arr = useId();
  const byId = new Map(nodes.map((n) => [n.id, n]));
  const cols = Math.max(...nodes.map((n) => n.col)) + 1;
  const rows = Math.max(...nodes.map((n) => n.row)) + 1;
  const width = PAD * 2 + cols * W + (cols - 1) * GX;
  const height = PAD * 2 + rows * H + (rows - 1) * GY;
  const x = (n: FlowNode) => PAD + n.col * (W + GX);
  const y = (n: FlowNode) => PAD + n.row * (H + GY);

  const path = (a: FlowNode, b: FlowNode) => {
    if (a.row === b.row) {
      const fwd = b.col > a.col;
      const x1 = fwd ? x(a) + W : x(a), x2 = fwd ? x(b) : x(b) + W, yy = y(a) + H / 2;
      return `M${x1},${yy} L${x2},${yy}`;
    }
    if (a.col === b.col) {
      const down = b.row > a.row;
      const xx = x(a) + W / 2, y1 = down ? y(a) + H : y(a), y2 = down ? y(b) : y(b) + H;
      return `M${xx},${y1} L${xx},${y2}`;
    }
    const x1 = b.col > a.col ? x(a) + W : x(a), y1 = y(a) + H / 2;
    const x2 = x(b) + W / 2, y2 = b.row > a.row ? y(b) : y(b) + H;
    return `M${x1},${y1} L${x2},${y1} L${x2},${y2}`;
  };

  return (
    <div className="flowpage">
      <div className="flowcard">
        <div className="flowtitle">{title}<button className="btn small helpflow" title="Hướng dẫn quy trình này" onClick={() => { location.hash = `/help/${topicForModule(location.hash.replace(/^#\/?/, "").split("/")[0])}`; }}><Icon name="help" size={14} /> Hướng dẫn</button></div>
        <div className="flowcanvas" style={{ width, height }}>
          <svg width={width} height={height} className="flowsvg">
            <defs>
              <marker id={arr} viewBox="0 0 10 10" refX="9" refY="5" markerWidth="7" markerHeight="7" orient="auto-start-reverse">
                <path d="M0,0 L10,5 L0,10 z" fill="var(--faint)" />
              </marker>
            </defs>
            {edges.map(([f, t]) => {
              const a = byId.get(f), b = byId.get(t);
              return a && b ? <path key={f + t} d={path(a, b)} stroke="var(--faint)" strokeWidth={1.6} fill="none" markerEnd={`url(#${arr})`} strokeDasharray={b.tone === "book" ? "5 4" : undefined} /> : null;
            })}
          </svg>
          {nodes.map((n) => (
            <button key={n.id} className={"flownode " + (n.tone ?? "doc")} style={{ left: x(n), top: y(n), width: W, height: H }} onClick={n.onClick} disabled={!n.onClick}>
              <span className="flowicon"><Icon name={n.icon} size={26} /></span>
              <span>{n.label}</span>
            </button>
          ))}
        </div>
      </div>
      {links && links.length > 0 && (
        <aside className="flowlinks">
          <div className="flowlinks-title">Liên quan</div>
          {links.map((l) => (
            <button key={l.label} onClick={l.onClick}><Icon name="report" size={15} /> {l.label}</button>
          ))}
        </aside>
      )}
    </div>
  );
}
