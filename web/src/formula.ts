
export type Ast = { n: number } | { v: string } | { op: "+" | "-" | "*" | "/"; a: Ast; b: Ast } | { neg: Ast };

export function parseFormula(src: string): { ast: Ast; vars: string[] } | { error: string } {
  const toks: string[] = [];
  const s = src.replace(/\s+/g, "").toUpperCase();
  if (!s) return { error: "Chưa nhập công thức." };
  for (let i = 0; i < s.length; ) {
    const m = /^(\d+(?:[.,]\d+)?|[A-Z]|[-+*/()])/.exec(s.slice(i));
    if (!m) return { error: `Không hiểu ký tự "${s[i]}". Chỉ dùng chữ cái cột, số, + - * / và ngoặc.` };
    toks.push(m[1]);
    i += m[1].length;
  }
  let p = 0;
  const vars = new Set<string>();
  const peek = () => toks[p];
  function primary(): Ast {
    const t = toks[p++];
    if (t === undefined) throw new Error("Công thức thiếu số hoặc cột ở cuối.");
    if (t === "(") { const e = expr(); if (toks[p++] !== ")") throw new Error("Thiếu dấu đóng ngoặc."); return e; }
    if (t === "-") return { neg: primary() };
    if (t === "+") return primary();
    if (/^[A-Z]$/.test(t)) { vars.add(t); return { v: t }; }
    if (/^\d/.test(t)) return { n: Number(t.replace(",", ".")) };
    throw new Error(`Không hiểu "${t}".`);
  }
  function term(): Ast {
    let a = primary();
    while (peek() === "*" || peek() === "/") { const op = toks[p++] as "*" | "/"; a = { op, a, b: primary() }; }
    return a;
  }
  function expr(): Ast {
    let a = term();
    while (peek() === "+" || peek() === "-") { const op = toks[p++] as "+" | "-"; a = { op, a, b: term() }; }
    return a;
  }
  try {
    const ast = expr();
    if (p < toks.length) return { error: `Thừa "${toks[p]}" trong công thức.` };
    return { ast, vars: [...vars] };
  } catch (e) {
    return { error: (e as Error).message };
  }
}

export function evalFormula(ast: Ast, vals: Record<string, number | undefined>): number | null {
  if ("n" in ast) return ast.n;
  if ("v" in ast) { const x = vals[ast.v]; return x === undefined || Number.isNaN(x) ? null : x; }
  if ("neg" in ast) { const x = evalFormula(ast.neg, vals); return x === null ? null : -x; }
  const a = evalFormula(ast.a, vals), b = evalFormula(ast.b, vals);
  if (a === null || b === null) return null;
  switch (ast.op) {
    case "+": return a + b;
    case "-": return a - b;
    case "*": return a * b;
    case "/": return b === 0 ? null : a / b;
  }
}

export const colLetter = (i: number) => String.fromCharCode(65 + i);
export interface FormulaCol { name: string; expr: string; percent?: boolean }
