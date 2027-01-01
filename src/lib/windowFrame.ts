import { availableMonitors, currentMonitor, getCurrentWindow, primaryMonitor, type Monitor } from '@tauri-apps/api/window';
import { dragBar, drawBlocks, isTauriRuntime, placeBar, type Block } from './tauriBridge';

/** Margem transparente em volta do desenho, para a sombra. Igual a --frame no CSS. */
const FRAME = 24;
/** Largura da barra aberta, a peça mais larga. Igual a --wide no CSS. */
const WIDE = 470;
/** A barra parada. Iguais a --rest e --thin no CSS. */
const REST = { width: 206, height: 40 };
/** Folga entre o desenho e a borda da tela. */
const EDGE = 8;
/** A janela é uma folha transparente que nunca muda de tamanho: assim, nada pula quando uma nota abre. */
export const SHEET = { width: WIDE + FRAME * 2, height: 640 };
const SETTINGS_SIZE = { width: 820, height: 620 };
/** Distância da base da tela quando o sistema não informa a área útil (altura comum do Dock). */
const DOCK_FALLBACK = 88;
const PLACE_KEY = 'opendive.spot';

/** O centro da barra parada na tela. É o que a pessoa escolhe quando arrasta. */
export interface Spot {
  x: number;
  y: number;
}
export interface Area {
  left: number;
  top: number;
  right: number;
  bottom: number;
}
export interface Layout {
  /** Para onde as notas abrem: sempre o lado com mais espaço. */
  side: 'down' | 'up';
  /** Canto da janela. */
  x: number;
  y: number;
  /** Centro da barra, contado do começo do desenho. Perto da borda, ela sai do meio da janela. */
  center: number;
  /** Altura que a barra e as notas podem usar sem sair da área livre. */
  room: number;
}

const clamp = (value: number, min: number, max: number) => Math.max(min, Math.min(value, max));

/**
 * No alto, para a direita e abaixo da barra de endereço dos navegadores: é onde menos se lê.
 * Só vale até a pessoa arrastar.
 */
export function firstSpot(area: Area): Spot {
  return { x: area.right - 190, y: area.top + 120 };
}

export function layoutAt(spot: Spot, area: Area): Layout {
  const x = clamp(spot.x, area.left + EDGE + REST.width / 2, area.right - EDGE - REST.width / 2);
  const y = clamp(spot.y, area.top + EDGE + REST.height / 2, area.bottom - EDGE - REST.height / 2);
  const start = clamp(x - WIDE / 2, area.left + EDGE, area.right - EDGE - WIDE);
  const side = y <= (area.top + area.bottom) / 2 ? 'down' : 'up';
  const edge = side === 'down' ? y - REST.height / 2 : y + REST.height / 2;
  const free = side === 'down' ? area.bottom - EDGE - edge : edge - area.top - EDGE;
  return {
    side,
    x: start - FRAME,
    y: side === 'down' ? edge - FRAME : edge + FRAME - SHEET.height,
    center: x - start,
    room: Math.min(free, SHEET.height - FRAME * 2),
  };
}

/** Desfaz layoutAt: o centro da barra parada em uma janela que está neste lugar. */
function spotOf(now: Layout): Spot {
  return {
    x: now.x + FRAME + now.center,
    y: now.side === 'down' ? now.y + FRAME + REST.height / 2 : now.y + SHEET.height - FRAME - REST.height / 2,
  };
}

export interface Frame {
  x: number;
  y: number;
  width: number;
  height: number;
}

/** O espaço da barra com uma nota de autorização, que pode surgir a qualquer momento da tarefa. */
const BUSY = { width: 340, height: 200 };
/** Quanto pode ficar coberto sem atrapalhar. Os botões de um painel ficam na beirada dele. */
const TOLERATED = 0.02;
/** De uma janela maior que esta parte da tela não há para onde sair, e só mudaria o que fica coberto. */
const LARGE = 0.4;

function busyFrame(spot: Spot, area: Area): Frame {
  const at = layoutAt(spot, area);
  const top = at.side === 'down' ? at.y + FRAME : at.y + SHEET.height - FRAME - BUSY.height;
  return { x: at.x + FRAME + clamp(at.center - BUSY.width / 2, 0, WIDE - BUSY.width), y: top, ...BUSY };
}

/**
 * Onde a barra menos cobre a janela em que o OpenDive está trabalhando. Só sai do lugar da pessoa
 * por causa de uma janela pequena, como um painel, e quando isso ajuda de verdade. Uma vez fora,
 * fica onde está (`now`) enquanto não atrapalhar: ir e voltar no meio da tarefa cansa mais.
 */
export function stepAside(home: Spot, area: Area, work: Frame, already: Spot = home): Spot {
  const covered = (spot: Spot) => {
    const bar = busyFrame(spot, area);
    const across = Math.min(bar.x + bar.width, work.x + work.width) - Math.max(bar.x, work.x);
    const down = Math.min(bar.y + bar.height, work.y + work.height) - Math.max(bar.y, work.y);
    // Um painel pequeno quase todo coberto pesa tanto quanto a barra toda sobre uma janela grande.
    return (Math.max(across, 0) * Math.max(down, 0)) / Math.min(bar.width * bar.height, work.width * work.height);
  };
  const large = work.width * work.height > LARGE * (area.right - area.left) * (area.bottom - area.top);
  const now = covered(already);
  if (large || now <= TOLERATED) return already;
  const spots = [home.x, area.left, area.right].flatMap((x) => [home.y, area.top, area.bottom].map((y) => ({ x, y })));
  const far = (s: Spot) => Math.hypot(s.x - home.x, s.y - home.y);
  const best = spots.reduce((a, b) => {
    const gain = covered(a) - covered(b);
    return gain > 0.02 || (Math.abs(gain) <= 0.02 && far(b) < far(a)) ? b : a;
  });
  return covered(best) < now / 2 ? best : already;
}

/** Onde a pessoa quer a barra. Só muda quando ela arrasta. */
let home: Spot | null = null;
let shown: Layout | null = null;
/** Enquanto a pessoa segura a barra, nada mais a move. */
let dragging = false;
let inSettings = false;
/** A janela em uso durante a tarefa. Depois dela, a barra volta para onde a pessoa a deixou. */
let work: Frame | null = null;
/** Para onde a barra saiu durante a tarefa. */
let aside: Spot | null = null;
let queue: Promise<void> = Promise.resolve();

/** Uma mudança de cada vez: a posição lida no meio de outra troca sairia errada. */
function enqueue(task: () => Promise<void>): Promise<void> {
  queue = queue.then(task).catch((err) => {
    console.warn('[OpenDive] Não foi possível ajustar a janela:', err);
  });
  return queue;
}

/** O que se usa com o mouse. O resto da barra e das notas serve para arrastar. */
const NOT_A_HANDLE = 'button, input, textarea, select, a, label, summary, pre, [data-text]';

export function isHandle(target: EventTarget | null): boolean {
  return target instanceof Element && !target.closest(NOT_A_HANDLE);
}

/** A barra parada é toda alça: um toque sem arrastar abre o campo. */
export const BAR_CLICK = 'opendive:bar-click';

document.addEventListener('mousedown', (e) => {
  if (e.button !== 0 || !isHandle(e.target)) return;
  // Sem isto, o campo perderia o foco a cada arraste.
  e.preventDefault();
  void drag(e.target as Element);
});

async function drag(target: Element): Promise<void> {
  let went: [number, number] | null = null;
  if (isTauriRuntime()) {
    dragging = true;
    try {
      went = await dragBar();
      if (went && !inSettings) await leaveAt(went);
    } catch (err) {
      console.warn('[OpenDive] Não foi possível acompanhar o arraste:', err);
    } finally {
      dragging = false;
    }
  }
  if (!went) target.dispatchEvent(new CustomEvent(BAR_CLICK, { bubbles: true }));
  // Ao soltar, ela volta para a área livre, em vez de ficar embaixo do Dock ou fora da tela.
  else await settle(true);
}

/** Conta pelo caminho do mouse, e não pelo lugar da janela, que o macOS pode ter segurado antes. */
async function leaveAt([dx, dy]: [number, number]): Promise<void> {
  if (!shown) return;
  const from = spotOf(shown);
  home = { x: from.x + dx, y: from.y + dy };
  // Quem arrastou escolheu o lugar: a barra não sai mais dali por causa desta janela.
  work = null;
  aside = null;
  const area = await nearestArea(home);
  if (!area) return;
  // A posição guardada vale para a próxima abertura, então nunca pode ser fora da tela.
  home = spotOf(layoutAt(home, area));
  localStorage.setItem(PLACE_KEY, JSON.stringify(home));
}

function areaOf(monitor: Monitor): Area {
  const scale = monitor.scaleFactor;
  const pos = monitor.position.toLogical(scale);
  const size = monitor.size.toLogical(scale);
  const work = monitor.workArea;
  if (!work) {
    return { left: pos.x, right: pos.x + size.width, top: pos.y, bottom: pos.y + size.height - DOCK_FALLBACK };
  }
  // Sem a barra de menus e sem o Dock, que também pode ficar em um dos lados.
  const at = work.position.toLogical(scale);
  const room = work.size.toLogical(scale);
  return { left: at.x, right: at.x + room.width, top: at.y, bottom: at.y + room.height };
}

/**
 * A tela em que a barra está. Não serve perguntar pela tela da janela: a folha é maior que a barra
 * e pode ter o meio em outra. Sem nenhuma por perto, quem tirou o monitor externo a deixou lá.
 */
async function nearestArea(spot: Spot): Promise<Area | null> {
  for (const monitor of await availableMonitors()) {
    const scale = monitor.scaleFactor;
    const at = monitor.position.toLogical(scale);
    const size = monitor.size.toLogical(scale);
    if (spot.x >= at.x && spot.x < at.x + size.width && spot.y >= at.y && spot.y < at.y + size.height) {
      return areaOf(monitor);
    }
  }
  const main = (await primaryMonitor()) ?? (await currentMonitor());
  return main && areaOf(main);
}

function savedSpot(): Spot | null {
  try {
    const saved = JSON.parse(localStorage.getItem(PLACE_KEY) ?? 'null') as Spot | null;
    return saved && Number.isFinite(saved.x) && Number.isFinite(saved.y) ? saved : null;
  } catch {
    return null;
  }
}

/** Põe a barra no lugar dela. Chamar de novo sem nada ter mudado não faz diferença na tela. */
export function settle(glide = false): Promise<void> {
  const root = document.documentElement;
  if (!isTauriRuntime()) root.dataset.side = 'down';
  if (!isTauriRuntime() || dragging || inSettings) return Promise.resolve();
  return enqueue(async () => {
    home ??= savedSpot();
    const area = await nearestArea(home ?? { x: NaN, y: NaN });
    if (!area || dragging || inSettings) return;
    home ??= firstSpot(area);
    aside = work ? stepAside(home, area, work, aside ?? home) : null;
    const spot = aside ?? home;
    shown = layoutAt(spot, area);
    root.dataset.side = shown.side;
    root.style.setProperty('--center', `${shown.center}px`);
    root.style.setProperty('--room', `${shown.room}px`);
    await placeBar(SHEET.width, SHEET.height, { x: shown.x, y: shown.y }, glide);
  }).finally(() => {
    // Nada aparece antes de a barra ter lugar, mas um erro aqui não pode deixá-la invisível.
    root.dataset.side ??= 'down';
  });
}

export function workOn(frame: Frame | null): void {
  if (JSON.stringify(frame) === JSON.stringify(work)) return;
  work = frame;
  void settle(true);
}

/** Quadros iguais seguidos até concluir que nada mais se mexe. */
const QUIET_FRAMES = 6;

function measure(stage: HTMLElement): Block[] {
  return [...stage.querySelectorAll<HTMLElement>('[data-block]')].flatMap((el) => {
    const { x, y, width, height } = el.getBoundingClientRect();
    if (width === 0 || height === 0) return [];
    return [{ x, y, width, height, radius: parseFloat(getComputedStyle(el).borderTopLeftRadius) || 0 }];
  });
}

/**
 * Conta ao sistema o que está desenhado: o vidro fica só atrás disso, e no resto da janela o mouse
 * passa para o app de trás. Acompanha as animações quadro a quadro e para quando tudo para.
 */
export function followBlocks(stage: HTMLElement): () => void {
  if (!isTauriRuntime() || typeof ResizeObserver === 'undefined') return () => {};
  let frame = 0;
  let quiet = 0;
  let last = '';
  const look = () => {
    frame = 0;
    const blocks = measure(stage);
    const now = JSON.stringify(blocks);
    quiet = now === last ? quiet + 1 : 0;
    if (now !== last) {
      last = now;
      void drawBlocks(blocks).then(
        (glass) => (document.documentElement.dataset.glass = String(glass)),
        (err) => console.warn('[OpenDive] Não foi possível desenhar o vidro:', err)
      );
    }
    if (quiet < QUIET_FRAMES) frame = requestAnimationFrame(look);
  };
  const wake = () => {
    quiet = 0;
    frame ||= requestAnimationFrame(look);
  };
  const sizes = new ResizeObserver(wake);
  const watchAll = () => {
    sizes.disconnect();
    stage.querySelectorAll('[data-block]').forEach((el) => sizes.observe(el));
    wake();
  };
  const changes = new MutationObserver(watchAll);
  changes.observe(stage, { childList: true, subtree: true, characterData: true });
  const place = new MutationObserver(wake);
  place.observe(document.documentElement, { attributes: true, attributeFilter: ['style', 'data-side'] });
  stage.addEventListener('scroll', wake, true);
  watchAll();
  return () => {
    cancelAnimationFrame(frame);
    sizes.disconnect();
    changes.disconnect();
    place.disconnect();
    stage.removeEventListener('scroll', wake, true);
  };
}

/** Abre os ajustes no meio da tela. */
export function openSettingsFrame(): Promise<void> {
  inSettings = true;
  if (!isTauriRuntime()) return Promise.resolve();
  return enqueue(async () => {
    const area = await nearestArea(home ?? { x: NaN, y: NaN });
    // Os ajustes ocupam a janela toda, com fundo próprio.
    await drawBlocks(null);
    // Sem isto, os ajustes cobririam o painel de permissões do macOS que eles mesmos abrem.
    await getCurrentWindow().setAlwaysOnTop(false);
    await placeBar(
      SETTINGS_SIZE.width,
      SETTINGS_SIZE.height,
      area && {
        x: (area.left + area.right - SETTINGS_SIZE.width) / 2,
        y: (area.top + area.bottom - SETTINGS_SIZE.height) / 2,
      },
      false
    );
  });
}

/** Devolve a janela à barra. */
export function closeSettingsFrame(): void {
  inSettings = false;
  if (isTauriRuntime()) void enqueue(() => getCurrentWindow().setAlwaysOnTop(true));
  void settle();
}

export async function hideBar(): Promise<void> {
  if (isTauriRuntime()) await getCurrentWindow().hide();
}
