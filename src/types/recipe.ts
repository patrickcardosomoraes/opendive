/** O que a pessoa mostrou uma vez, em passos. O motor confere tudo de novo antes de usar. */
export type Does =
  | { kind: 'open_app' }
  | { kind: 'click'; role: string; title: string }
  | { kind: 'read'; label: string; below: boolean }
  | { kind: 'back' }
  | { kind: 'write'; text: string }
  | { kind: 'press'; keys: string[] }
  | { kind: 'person'; why: string };

export interface RecipeStep {
  id: string;
  app: string;
  does: Does;
  expect: string | null;
  each: boolean;
}

export interface Recipe {
  id: string;
  name: string;
  createdAt: string;
  steps: RecipeStep[];
  items: string[];
  limits: { onlyRead: boolean; maxItems: number; apartAbove: number | null };
}

export interface Rehearsal {
  id: string;
  recipe: Recipe;
  items: string[];
  once: string[];
  each: string[];
  changes: string[];
  found: string[];
  notFound: string[];
  unknown: string[];
  blocked: string[];
}

export interface ItemResult {
  item: string;
  state: 'ok' | 'apart' | 'skipped' | 'not_done';
  fields: { name: string; value: string; line: string; place: string }[];
  notes: string[];
  done: { at: string; text: string; ok: boolean }[];
}

export interface Receipt {
  id: string;
  name: string;
  startedAt: string;
  endedAt: string;
  items: ItemResult[];
  stopped: string | null;
  onlyRead: boolean;
  written: { app: string; place: string; text: string }[];
}

export type RepeatChoice = 'again' | 'skip' | 'stop';

export type RepeatEvent =
  | { kind: 'started'; name: string; total: number }
  | { kind: 'step'; item: string; index: number; text: string }
  | { kind: 'paused'; id: string; item: string; reason: string; person: boolean; index: number }
  | { kind: 'resumed' }
  | { kind: 'item'; result: ItemResult; index: number }
  | { kind: 'ended'; receipt: Receipt }
  | { kind: 'failed'; message: string };

export type TeachEvent = { kind: 'act'; text: string } | { kind: 'private'; on: boolean };
