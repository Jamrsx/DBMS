/**
 * Lays JSON out over lines without changing any value: JSON.parse would round long numbers
 * (12345678901234567890) and turn 1.0 into 1. Null when the text isn't JSON.
 */
export function indentJson(text: string): string | null {
  try {
    JSON.parse(text);
  } catch {
    return null;
  }
  const tokens = text.match(/"(?:\\.|[^"\\])*"|[{}[\],:]|[^\s{}[\],:"]+/g) ?? [];
  const out: string[] = [];
  let depth = 0;
  const line = () => "\n" + "  ".repeat(depth);
  tokens.forEach((t, i) => {
    if (t === "{" || t === "[") {
      depth++;
      const next = tokens[i + 1];
      out.push(t, next === "}" || next === "]" ? "" : line());
    } else if (t === "}" || t === "]") {
      depth--;
      const before = tokens[i - 1];
      out.push(before === "{" || before === "[" ? "" : line(), t);
    } else if (t === ",") out.push(t, line());
    else if (t === ":") out.push(": ");
    else out.push(t);
  });
  return out.join("");
}
