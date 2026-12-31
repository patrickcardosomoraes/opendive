import { act, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { App } from '../App';
import { asTable, engine, readAmount, readItems, receiptTitle } from '../lib/recipes';
import type { ItemResult, Receipt, Recipe, Rehearsal, RepeatEvent, TeachEvent } from '../types/recipe';

const recipe: Recipe = {
  id: 'r1',
  name: 'Ler nota',
  createdAt: '2026-12-31T21:00:00Z',
  steps: [
    { id: 'a', app: 'Safari', does: { kind: 'open_app' }, expect: null, each: false },
    { id: 'b', app: 'Safari', does: { kind: 'click', role: 'AXLink', title: 'Nota {item}' }, expect: '{item}', each: true },
    { id: 'c', app: 'Safari', does: { kind: 'read', label: 'Valor total', below: false }, expect: null, each: true },
    { id: 'd', app: 'Safari', does: { kind: 'back' }, expect: null, each: true },
  ],
  items: ['1042', '1043'],
  limits: { onlyRead: true, maxItems: 2, apartAbove: null },
};

const plan = (over: Partial<Rehearsal> = {}): Rehearsal => ({
  id: 'p1',
  recipe,
  items: ['1042', '1043'],
  once: ['Abrir o Safari'],
  each: ['Clicar em “Nota 1042”', 'Ler “Valor total”'],
  changes: [],
  found: ['Nota 1042'],
  notFound: ['Nota 1043'],
  unknown: ['O que está dentro de cada item só aparece quando eu abrir'],
  blocked: [],
  ...over,
});

const read = (item: string, value: string, over: Partial<ItemResult> = {}): ItemResult => ({
  item,
  state: 'ok',
  fields: [{ name: 'Valor total', value, line: `Valor total: ${value}`, place: `Nota fiscal ${item}` }],
  notes: [],
  done: [{ at: '2026-12-31T21:00:01Z', text: `Cliquei em “Nota ${item}”`, ok: true }],
  ...over,
});

const receipt: Receipt = {
  id: 'x',
  name: 'Ler nota',
  startedAt: '2026-12-31T21:00:00Z',
  endedAt: '2026-12-31T21:00:06Z',
  items: [read('1042', 'R$ 1.250,00'), read('1043', '', { state: 'apart', fields: [], notes: ['Não achei “Valor total”'] })],
  stopped: null,
  onlyRead: true,
  written: [],
};

/** Abre o app com o motor nas mãos do teste, já na lista de tarefas ensinadas. */
const open = async (kept: Recipe[] = []) => {
  let teach: (e: TeachEvent) => void = () => {};
  let repeat: (e: RepeatEvent) => void = () => {};
  vi.spyOn(engine, 'onTeach').mockImplementation(async (h) => ((teach = h), () => {}));
  vi.spyOn(engine, 'onRepeat').mockImplementation(async (h) => ((repeat = h), () => {}));
  vi.spyOn(engine, 'list').mockResolvedValue(kept);
  vi.spyOn(engine, 'start').mockResolvedValue();
  vi.spyOn(engine, 'finish').mockResolvedValue(recipe);
  const save = vi.spyOn(engine, 'save').mockImplementation(async (r) => r);
  const rehearse = vi.spyOn(engine, 'rehearse').mockResolvedValue(plan());
  const start = vi.spyOn(engine, 'repeat').mockResolvedValue();
  const answer = vi.spyOn(engine, 'answer').mockResolvedValue();
  const user = userEvent.setup();
  render(<App />);
  fireEvent.mouseDown((await screen.findByLabelText('O que você quer fazer')).closest('form')!);
  await user.click(await screen.findByRole('button', { name: 'Ensinar uma tarefa' }));
  return {
    user,
    save,
    rehearse,
    start,
    answer,
    teach: (e: TeachEvent) => act(() => teach(e)),
    repeat: (e: RepeatEvent) => act(() => repeat(e)),
  };
};

beforeEach(() => {
  vi.restoreAllMocks();
  localStorage.clear();
});

describe('ensinar uma tarefa', () => {
  it('acompanha a demonstração, vira receita, ensaia e só repete com o sim', async () => {
    const { user, teach, save, start } = await open();
    await user.click(within(await screen.findByRole('log', { name: 'Ensinar uma tarefa' })).getByRole('button', { name: 'Ensinar uma tarefa' }));
    expect(await screen.findByText(/Senhas não são gravadas/)).toBeInTheDocument();
    teach({ kind: 'act', text: 'Clicou em “Nota 1042”' });
    expect(screen.getByText('Clicou em “Nota 1042”')).toBeInTheDocument();
    expect(screen.getByText('1 passo')).toBeInTheDocument();
    teach({ kind: 'private', on: true });
    expect(screen.getByText(/não estou guardando nada/)).toBeInTheDocument();
    await user.click(screen.getByRole('button', { name: 'Terminar' }));

    const items = await screen.findByLabelText(/Repetir para/);
    expect(items).toHaveValue('1042, 1043');
    expect(save).not.toHaveBeenCalled();
    await user.clear(items);
    await user.type(items, '1043; 1050');
    await user.type(screen.getByLabelText('Separar valores acima de'), '5.000,50');
    await user.click(screen.getByRole('button', { name: /Tirar o passo 4/ }));
    await user.click(screen.getByRole('button', { name: 'Guardar e ensaiar' }));
    expect(save.mock.calls[0][0]).toMatchObject({ items: ['1043', '1050'], limits: { onlyRead: true, apartAbove: 5000.5 } });
    expect(save.mock.calls[0][0].steps).toHaveLength(3);

    expect(await screen.findByText('Este foi só o ensaio: nada foi clicado nem mudado.')).toBeInTheDocument();
    expect(screen.getByText('Nada. Eu só abro e leio.')).toBeInTheDocument();
    expect(start).not.toHaveBeenCalled();
    const go = screen.getByRole('button', { name: 'Repetir os 2' });
    // Um clique que já vinha a caminho não vale como sim.
    expect(go).toBeDisabled();
    await waitFor(() => expect(go).toBeEnabled());
    await user.click(go);
    expect(start).toHaveBeenCalledWith('p1');
  });

  it('não oferece repetir quando o ensaio acha um impedimento', async () => {
    const { user, rehearse } = await open([recipe]);
    rehearse.mockResolvedValue(plan({ blocked: ['“Pagar” é um controle que pode mudar alguma coisa'] }));
    await user.click(await screen.findByRole('button', { name: 'Abrir Ler nota' }));
    await user.click(await screen.findByRole('button', { name: 'Guardar e ensaiar' }));
    expect(await screen.findByText('Assim eu não posso repetir')).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: /^Repetir/ })).not.toBeInTheDocument();
  });

  it('pede para voltar ao começo quando nenhum item está à vista', async () => {
    const { user, rehearse } = await open([recipe]);
    rehearse.mockResolvedValueOnce(plan({ found: [], notFound: ['Nota 1042', 'Nota 1043'] }));
    rehearse.mockResolvedValueOnce(plan({ id: 'p2' }));
    await user.click(await screen.findByRole('button', { name: 'Abrir Ler nota' }));
    await user.click(await screen.findByRole('button', { name: 'Guardar e ensaiar' }));
    expect(await screen.findByText('Volte para a tela em que a tarefa começa')).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: /^Repetir/ })).not.toBeInTheDocument();
    await user.click(screen.getByRole('button', { name: 'Ensaiar de novo' }));
    expect(await screen.findByRole('button', { name: 'Repetir os 2' })).toBeDisabled();
  });

  it('para quando a tela é outra, espera a pessoa e termina com o recibo', async () => {
    const { user, repeat, answer } = await open();
    repeat({ kind: 'started', name: 'Ler nota', total: 2 });
    repeat({ kind: 'step', item: '1042', index: 0, text: 'Ler “Valor total”' });
    expect(screen.getByText('Repetindo 1 de 2')).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Parar' })).toBeInTheDocument();
    repeat({ kind: 'item', result: receipt.items[0], index: 0 });
    expect(screen.getByText('R$ 1.250,00')).toBeInTheDocument();
    repeat({ kind: 'paused', id: 'q', item: '1043', reason: 'Não achei “Nota 1043” na tela', person: false, index: 1 });
    expect(screen.getByRole('button', { name: 'Parar aqui' })).toHaveFocus();
    expect(screen.getByRole('button', { name: 'Parar' })).toBeInTheDocument();
    const skip = screen.getByRole('button', { name: 'Pular este' });
    await waitFor(() => expect(skip).toBeEnabled());
    await user.click(skip);
    expect(answer).toHaveBeenCalledWith('q', 'skip');
    repeat({ kind: 'resumed' });
    expect(screen.queryByRole('button', { name: 'Pular este' })).not.toBeInTheDocument();

    repeat({ kind: 'ended', receipt });
    expect(screen.getByText('1 pronto, 1 para você olhar')).toBeInTheDocument();
    expect(screen.getByText('Não achei “Valor total”')).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: 'Desfazer' })).not.toBeInTheDocument();
    await user.click(screen.getByRole('button', { name: 'Ver as provas' }));
    expect(screen.getByText('“Valor total: R$ 1.250,00”, em Nota fiscal 1042')).toBeInTheDocument();
  });

  it('desfaz só quando escreveu algo', async () => {
    const { user, repeat } = await open();
    const undo = vi.spyOn(engine, 'undo').mockResolvedValue('Desfiz o que escrevi.');
    repeat({ kind: 'ended', receipt: { ...receipt, onlyRead: false, written: [{ app: 'TextEdit', place: 'Sem Título', text: 'oi' }] } });
    await user.click(screen.getByRole('button', { name: 'Desfazer' }));
    expect(undo).toHaveBeenCalled();
    expect(await screen.findByText(/Desfiz o que escrevi/)).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: 'Desfazer' })).not.toBeInTheDocument();
  });
});

describe('leitura do que a pessoa escreve', () => {
  it('entende listas, valores e monta a tabela sem virar fórmula', () => {
    expect(readItems('1042, 1043;\n1044 ,')).toEqual(['1042', '1043', '1044']);
    expect([readAmount('R$ 5.000,50'), readAmount('5000'), readAmount('')]).toEqual([5000.5, 5000, null]);
    expect(asTable({ ...receipt, items: [read('1042', '=1+1')] })).toBe("Item\tValor total\tPara olhar\n1042\t'=1+1\t");
    expect(receiptTitle({ ...receipt, items: [read('1', 'a', { state: 'skipped' }), read('2', 'b', { state: 'not_done' })] })).toBe(
      '0 prontos, 1 pulado, 1 não feito'
    );
  });
});
