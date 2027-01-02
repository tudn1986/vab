export function CellText({ children }: { children: string }) {
  return <div className="celltext" title={children.length > 40 ? children : undefined}>{children}</div>;
}
