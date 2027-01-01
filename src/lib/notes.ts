import type { Answer } from '../types/opendive';
import { actionPhrase, isActive, type Conversation, type StepItem } from './session';

/** Um pedido e tudo o que ele rendeu. Cada um vira uma nota. */
export interface Exchange {
  id: string;
  request: string;
  from: string | null;
  /** O que a pessoa escreveu no meio da tarefa. */
  during: string[];
  said: string | null;
  steps: StepItem[];
  notices: string[];
  answer: Answer | null;
  problem: { status: 'blocked' | 'error'; text: string } | null;
  /** O app de trás em que a tarefa terminou. */
  place: string | null;
  live: boolean;
}

/** Do mais novo para o mais antigo: o mais novo fica junto da barra. */
export function exchangesOf(chat: Conversation): Exchange[] {
  const all: Exchange[] = [];
  for (const item of chat.items) {
    if (item.kind === 'person' && !(item.during && all.length > 0)) {
      all.push({
        id: item.id,
        request: item.text,
        from: item.from,
        during: [],
        said: null,
        steps: [],
        notices: [],
        answer: null,
        problem: null,
        place: null,
        live: false,
      });
      continue;
    }
    // Sem um pedido antes, só um erro ao abrir: também precisa de uma nota.
    const now =
      all.at(-1) ??
      all[all.push({ id: item.id, request: '', from: null, during: [], said: null, steps: [], notices: [], answer: null, problem: null, place: null, live: false }) - 1];
    if (item.kind === 'person') now.during.push(item.text);
    else if (item.kind === 'say') now.said = item.text;
    else if (item.kind === 'step') now.steps.push(item);
    else if (item.kind === 'notice') now.notices.push(item.text);
    else if (item.kind === 'answer') now.answer = item.answer;
    else if (item.kind === 'place') now.place = item.app;
    else now.problem = { status: item.status, text: item.text };
  }
  const newest = all.at(-1);
  if (newest) newest.live = isActive(chat.status);
  return all.reverse();
}

/** Uma nota vazia só ocuparia a tela: o que está acontecendo já aparece na barra. */
export function hasContent(e: Exchange): boolean {
  return Boolean(
    e.said || e.answer || e.problem || e.from || e.notices.length || e.during.length || e.steps.some((s) => s.state === 'failed')
  );
}

/** A primeira frase vira título quando é curta. */
export function splitTitle(text: string): [title: string, rest: string] {
  const end = text.search(/[.!?:](\s|$)/);
  if (end < 0) return text.length <= 72 ? [text, ''] : ['', text];
  if (end > 72) return ['', text];
  const title = text[end] === '.' || text[end] === ':' ? text.slice(0, end) : text.slice(0, end + 1);
  return [title, text.slice(end + 1).trim()];
}

/** O que a nota diz, sem importar de onde veio. */
export function noteText(e: Exchange): { title: string; body: string } {
  if (e.answer) return { title: e.answer.headline, body: e.answer.detail };
  const [title, body] = splitTitle(e.problem ? splitDetail(e.problem.text)[0] : (e.said ?? ''));
  return { title, body };
}

/** O motor escreve o que o programa disse depois de "Detalhe:". */
export function splitDetail(text: string): [string, string | null] {
  const at = text.indexOf(' Detalhe: ');
  return at < 0 ? [text, null] : [text.slice(0, at), text.slice(at + ' Detalhe: '.length)];
}

const lowerFirst = (text: string) => text.charAt(0).toLowerCase() + text.slice(1);

export function stepText(step: StepItem): string {
  if (step.state === 'done') return actionPhrase(step.action, true);
  if (step.state === 'doing') return actionPhrase(step.action, false);
  const phrase = lowerFirst(actionPhrase(step.action, false));
  return step.state === 'failed' ? `Não deu certo: ${phrase}` : `Não terminei: ${phrase}`;
}

/** Cabe na barra sem cortar. */
const FITS_IN_BAR = 24;

/** O que está acontecendo agora, para a barra. */
export function doingNow(chat: Conversation): string {
  if (chat.status === 'approval') return 'Esperando você';
  const last = chat.items.at(-1);
  if (last?.kind === 'step' && last.state === 'doing') return stepText(last);
  // Atrás de outra janela, só a barra diz em que app ele está.
  const whole = chat.place ? `${chat.phase} · ${chat.place}` : chat.phase;
  return whole.length <= FITS_IN_BAR ? whole : chat.phase;
}
