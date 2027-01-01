import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import { useCallback, useEffect, useReducer } from 'react';
import type { Does, Receipt, Recipe, Rehearsal, RepeatChoice, RepeatEvent, ItemResult, TeachEvent } from '../types/recipe';
import { isTauriRuntime } from './tauriBridge';

/** O lugar do valor que muda a cada repetição. */
export const ITEM = '{item}';

/** Separado em um objeto para os testes poderem trocar o motor. */
export const engine = {
  start: () => invoke<void>('teach_start'),
  finish: () => invoke<Recipe>('teach_finish'),
  cancel: () => invoke<void>('teach_cancel'),
  list: () => (isTauriRuntime() ? invoke<Recipe[]>('list_recipes') : Promise.resolve<Recipe[]>([])),
  save: (recipe: Recipe) => invoke<Recipe>('save_recipe', { recipe }),
  remove: (id: string) => invoke<void>('delete_recipe', { id }),
  rehearse: (id: string) => invoke<Rehearsal>('rehearse_recipe', { id }),
  repeat: (rehearsalId: string) => invoke<void>('repeat_recipe', { rehearsalId }),
  answer: (id: string, choice: RepeatChoice) => invoke<void>('answer_repeat', { id, choice }),
  undo: () => invoke<string>('undo_repeat'),
  onTeach: (handler: (e: TeachEvent) => void): Promise<UnlistenFn> =>
    isTauriRuntime() ? listen<TeachEvent>('opendive://teach-event', (e) => handler(e.payload)) : Promise.resolve(() => {}),
  onRepeat: (handler: (e: RepeatEvent) => void): Promise<UnlistenFn> =>
    isTauriRuntime() ? listen<RepeatEvent>('opendive://repeat-event', (e) => handler(e.payload)) : Promise.resolve(() => {}),
};

export type Stage =
  | { at: 'closed' }
  | { at: 'list'; recipes: Recipe[] }
  | { at: 'teaching'; acts: string[]; hidden: boolean; ending: boolean }
  | { at: 'edit'; recipe: Recipe; isNew: boolean; busy: boolean }
  | { at: 'rehearsal'; plan: Rehearsal; busy: boolean }
  | { at: 'repeating'; name: string; total: number; now: string; index: number; results: ItemResult[]; paused: Paused | null }
  | { at: 'receipt'; receipt: Receipt; undone: string | null };

export type Paused = Extract<RepeatEvent, { kind: 'paused' }>;

export interface Teach {
  stage: Stage;
  problem: string | null;
}

type Change =
  | { kind: 'go'; stage: Stage }
  | { kind: 'problem'; text: string | null }
  | { kind: 'busy' }
  | { kind: 'teach'; event: TeachEvent }
  | { kind: 'repeat'; event: RepeatEvent };

export function teachReducer(state: Teach, change: Change): Teach {
  const { stage } = state;
  switch (change.kind) {
    case 'go':
      return { stage: change.stage, problem: null };
    case 'problem':
      // Depois de um erro, os botões voltam a responder.
      return {
        stage: 'busy' in stage ? { ...stage, busy: false } : stage.at === 'teaching' ? { ...stage, ending: false } : stage,
        problem: change.text,
      };
    case 'busy':
      return {
        stage: 'busy' in stage ? { ...stage, busy: true } : stage.at === 'teaching' ? { ...stage, ending: true } : stage,
        problem: null,
      };
    case 'teach':
      if (stage.at !== 'teaching') return state;
      return {
        ...state,
        stage:
          change.event.kind === 'act'
            ? { ...stage, acts: [...stage.acts, change.event.text] }
            : { ...stage, hidden: change.event.on },
      };
    case 'repeat': {
      const event = change.event;
      if (event.kind === 'started') {
        return {
          stage: { at: 'repeating', name: event.name, total: event.total, now: 'Começando', index: 0, results: [], paused: null },
          problem: null,
        };
      }
      if (event.kind === 'failed') return { stage: { at: 'closed' }, problem: event.message };
      if (event.kind === 'ended') return { stage: { at: 'receipt', receipt: event.receipt, undone: null }, problem: null };
      if (stage.at !== 'repeating') return state;
      if (event.kind === 'step') return { ...state, stage: { ...stage, now: event.text, index: event.index } };
      if (event.kind === 'paused') return { ...state, stage: { ...stage, paused: event, index: event.index } };
      if (event.kind === 'resumed') return { ...state, stage: { ...stage, paused: null } };
      return { ...state, stage: { ...stage, results: [...stage.results, event.result] } };
    }
  }
}

const said = (err: unknown) => (err instanceof Error ? err.message : String(err));

export function useTeach() {
  const [state, dispatch] = useReducer(teachReducer, { stage: { at: 'closed' }, problem: null });

  useEffect(() => {
    let over = false;
    const stops: UnlistenFn[] = [];
    const keep = (stop: UnlistenFn) => (over ? stop() : stops.push(stop));
    void engine.onTeach((event) => dispatch({ kind: 'teach', event })).then(keep);
    void engine.onRepeat((event) => dispatch({ kind: 'repeat', event })).then(keep);
    return () => {
      over = true;
      stops.forEach((stop) => stop());
    };
  }, []);

  const go = useCallback((stage: Stage) => dispatch({ kind: 'go', stage }), []);
  const attempt = useCallback(async (work: () => Promise<void>) => {
    try {
      await work();
    } catch (err) {
      dispatch({ kind: 'problem', text: said(err) });
    }
  }, []);

  const openList = useCallback(
    () => attempt(async () => go({ at: 'list', recipes: await engine.list() })),
    [attempt, go]
  );

  return {
    ...state,
    openList,
    close: () => go({ at: 'closed' }),
    dismiss: () => dispatch({ kind: 'problem', text: null }),
    start: () =>
      attempt(async () => {
        await engine.start();
        go({ at: 'teaching', acts: [], hidden: false, ending: false });
      }),
    finish: () => {
      dispatch({ kind: 'busy' });
      return engine.finish().then(
        (recipe) => go({ at: 'edit', recipe, isNew: true, busy: false }),
        (err) => dispatch({ kind: 'repeat', event: { kind: 'failed', message: said(err) } })
      );
    },
    cancel: () =>
      attempt(async () => {
        await engine.cancel();
        go({ at: 'closed' });
      }),
    edit: (recipe: Recipe) => go({ at: 'edit', recipe, isNew: false, busy: false }),
    remove: (id: string) =>
      attempt(async () => {
        await engine.remove(id);
        await openList();
      }),
    /** Guardar vem antes: o ensaio vale para a receita que está no arquivo. */
    rehearse: (recipe: Recipe) => {
      dispatch({ kind: 'busy' });
      return attempt(async () => {
        const kept = await engine.save(recipe);
        go({ at: 'rehearsal', plan: await engine.rehearse(kept.id), busy: false });
      });
    },
    repeat: (plan: Rehearsal) => {
      dispatch({ kind: 'busy' });
      return attempt(() => engine.repeat(plan.id));
    },
    answer: (id: string, choice: RepeatChoice) => attempt(() => engine.answer(id, choice)),
    undo: (receipt: Receipt) =>
      attempt(async () => {
        const undone = await engine.undo();
        go({ at: 'receipt', receipt: { ...receipt, written: [] }, undone });
      }),
  };
}

export type TeachTools = ReturnType<typeof useTeach>;

/** O verbo do passo, e o texto que a pessoa pode mudar. */
export function stepParts(does: Does, app: string): { verb: string; text: string | null } {
  switch (does.kind) {
    case 'open_app':
      return { verb: `Abrir o ${app}`, text: null };
    case 'click':
      return { verb: 'Clicar em', text: does.title };
    case 'read':
      return { verb: 'Ler', text: does.label };
    case 'write':
      return { verb: 'Escrever', text: does.text };
    case 'back':
      return { verb: 'Voltar para a página anterior', text: null };
    case 'press':
      return { verb: `Usar o atalho ${does.keys.join(' + ')}`, text: null };
    case 'person':
      return { verb: `Você: ${does.why.charAt(0).toLowerCase()}${does.why.slice(1)}`, text: null };
  }
}

export function withText(does: Does, text: string): Does {
  if (does.kind === 'click') return { ...does, title: text };
  if (does.kind === 'read') return { ...does, label: text };
  return does.kind === 'write' ? { ...does, text } : does;
}

export const readItems = (text: string) =>
  text
    .split(/[\n,;]+/)
    .map((i) => i.trim())
    .filter(Boolean);

/** "5.000,50" como número. Vazio é sem limite. */
export function readAmount(text: string): number | null {
  const plain = text.replace(/[^\d,]/g, '').replace(',', '.');
  const value = Number.parseFloat(plain);
  return Number.isFinite(value) ? value : null;
}

/** Para colar em uma planilha: uma linha por item. */
export function asTable(receipt: Receipt): string {
  const names = [...new Set(receipt.items.flatMap((i) => i.fields.map((f) => f.name)))];
  const cell = (text: string) => {
    const flat = text.replace(/[\t\n]+/g, ' ');
    // Uma célula que começa assim viraria fórmula na planilha.
    return /^[=+@-]/.test(flat) ? `'${flat}` : flat;
  };
  const rows = receipt.items.map((i) =>
    [i.item, ...names.map((n) => i.fields.find((f) => f.name === n)?.value ?? ''), i.notes.join(' ')].map(cell).join('\t')
  );
  return [['Item', ...names, 'Para olhar'].join('\t'), ...rows].join('\n');
}

const count = (n: number, one: string, many: string) => `${n} ${n === 1 ? one : many}`;

export function receiptTitle(receipt: Receipt): string {
  const of = (state: ItemResult['state']) => receipt.items.filter((i) => i.state === state).length;
  if (receipt.items.length === 1 && of('ok') === 1) return 'Pronto, conferido';
  return [
    count(of('ok'), 'pronto', 'prontos'),
    of('apart') > 0 && `${of('apart')} para você olhar`,
    of('skipped') > 0 && count(of('skipped'), 'pulado', 'pulados'),
    of('not_done') > 0 && count(of('not_done'), 'não feito', 'não feitos'),
  ]
    .filter(Boolean)
    .join(', ');
}
