export function RowCancel({ what, title, onClick }: { what: string; title?: string; onClick: () => void }) {
  return <button type="button" className="btn small ghost danger" aria-label={what} title={title ?? what} onClick={(e) => { e.stopPropagation(); onClick(); }} onDoubleClick={(e) => e.stopPropagation()}>Hủy</button>;
}
