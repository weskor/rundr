// The generator's one type guard for parsed JSON. Both parse boundaries use it: the CLI's JSON
// envelope (llm.ts) and the model's answer (validate.ts). Fields stay `unknown` and are checked
// where they are read.

export function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
}
