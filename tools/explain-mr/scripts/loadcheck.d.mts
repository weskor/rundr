export interface ProcessInfo {
  exe: string | null;
  cwd: string | null;
  argv0: string | null;
}
export interface Probe {
  jobs: number;
  cores: number;
  load1: number;
  game: string | null;
  reason: string;
}
export function isGameProcess(p: ProcessInfo): boolean;
export function findGame(): string | null;
export function jobsFor(state: { cores: number; load1: number; game: string | null }): number;
export function probe(): Probe;
export function jobs(): number;
