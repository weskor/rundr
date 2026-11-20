export type Sha = string;            // full 40-hex
export type HunkId = string;         // 12-hex: sha1(path + "\n" + header + "\n" + raw body lines)
export type Marker = ' ' | '+' | '-';

export interface DiffLine { marker: Marker; text: string; oldNo: number | null; newNo: number | null; noEol?: true }
export interface Hunk {
  id: HunkId; ref: string;           // ref = "H1".."Hn", numbered over the whole diff in order
  header: string;                    // the full "@@ -a,b +c,d @@ section" line
  oldStart: number; oldLines: number; newStart: number; newLines: number; section: string;
  lines: DiffLine[];
}
export type FileStatus = 'added' | 'modified' | 'deleted' | 'renamed';
export interface DiffFile {
  path: string; oldPath: string | null; status: FileStatus;
  binary: boolean; isLock: boolean;  // isLock from shared/lockfiles.ts
  additions: number; deletions: number; hunks: Hunk[];
}
export interface DiffModel { base: Sha; head: Sha; files: DiffFile[] }

export type ChangeSpec = { repo: string; title?: string; description?: string } &
  ({ range: string } | { pr: string } | { commit: string });
export interface Commit { sha: Sha; subject: string; body: string }
export interface ResolvedChange {
  repoRoot: string; repoKey: string; base: Sha; head: Sha;
  title: string; description: string; commits: Commit[];
  pr: number | null; forge: 'github' | 'gitlab' | null; label: string; // label e.g. "nudge #12", "rundr 479b583"
}

export type NodeKind = 'file' | 'module' | 'function' | 'type' | 'data' | 'actor' | 'external' | 'test' | 'config';
export interface WNode { id: string; label: string; kind: NodeKind; detail?: string }
export interface WEdge { from: string; to: string; label?: string }
export interface Step {
  id: string; title: string;
  narration: string;                 // plain text transcript, 20..90 words
  hunkId: HunkId; hunkRef: string; path: string;
  lineStart: number; lineEnd: number; // inclusive indices into hunk.lines, set by the validator
  excerpt: string;                   // "\n"-joined lines, each marker + text, equal to hunk.lines[lineStart..lineEnd]
  focus: string[];                   // node ids lit in this step, >= 1
  edges: [string, string][];         // edges active in this step (subset of walkthrough.edges)
}
export interface WalkthroughMeta {
  generatedAt: string; cli: 'claude' | 'none'; model: string | null;
  attempts: number; base: Sha; head: Sha; fallbackReasons?: string[];
}
export interface Walkthrough {
  version: 1; kind: 'walkthrough' | 'summary';
  title: string; summary: string;
  nodes: WNode[]; edges: WEdge[]; steps: Step[];   // kind 'summary': all three empty
  meta: WalkthroughMeta;
}

export interface HunkCoverage { seen: number[]; marked?: true; via: { review?: true; walkthrough?: true } }
export interface CoverageFile { version: 1; hunks: Record<HunkId, HunkCoverage> }  // seen: sorted indices into hunk.lines, changed lines only
export interface Note {
  id: string; hunkId: HunkId; path: string; scope: 'line' | 'hunk';
  lineIdx: number | null; oldNo: number | null; newNo: number | null;
  quote: string | null;              // the marker+text of the line for scope 'line'
  body: string; createdAt: string; updatedAt: string;
}
export interface NotesFile { version: 1; notes: Note[] }

export interface SessionData {
  id: string;                        // `${repoKey}/${base12}..${head12}`
  change: ResolvedChange; diff: DiffModel;
  walkthrough: Walkthrough | null; coverage: CoverageFile; notes: NotesFile;
  dwellMs: { line: number; step: number };  // from env, see section 5
}
