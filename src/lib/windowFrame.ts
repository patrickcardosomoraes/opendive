import { availableMonitors, currentMonitor, getCurrentWindow, primaryMonitor, type Monitor } from '@tauri-apps/api/window';
import { dragEnded, isTauriRuntime, placeBar } from './tauriBridge';

/** Margem transparente em volta da barra, onde a sombra é desenhada. Igual a --frame no CSS. */
const FRAME = 24;
/** Igual a --bar-width no CSS. */
const BAR_WIDTH = 500 + FRAME * 2;
const SETTINGS_SIZE = { width: 820, height: 620 };
/** Distância da base da tela quando o sistema não informa a área útil (altura comum do Dock). */
const DOCK_FALLBACK = 88;
const PLACE_KEY = 'opendive.place';

interface Anchor {
  x: number;
  bottom: number;
}
interface Area {
  left: number;
  top: number;
  right: number;
  bottom: number;
}

/** Onde fica a base da barra. Só muda quando a pessoa arrasta. */
let anchor: Anchor | null = null;
let barHeight = 0;
let dragged = false;
/** Enquanto a pessoa segura a barra, nada mais a move. */
let dragging = false;
let inSettings = false;
let queue: Promise<void> = Promise.resolve();

/** Uma mudança de cada vez: tamanho e posição lidos no meio de outra troca sairiam errados. */
function enqueue(task: () => Promise<void>): Promise<void> {
  queue = queue.then(task).catch((err) => {
    console.warn('[OpenDive] Não foi possível ajustar a janela:', err);
  });
  return queue;
}

/** O que se usa com o mouse. O resto da barra serve para arrastar. */
const NOT_A_HANDLE = 'button, input, textarea, select, a, label, summary, pre, [data-text]';

export function isHandle(target: EventTarget | null): boolean {
  return target instanceof Element && !target.closest(NOT_A_HANDLE);
}

if (isTauriRuntime()) {
  document.addEventListener('mousedown', (e) => {
    if (e.button !== 0 || !isHandle(e.target)) return;
    // Sem isto, o campo perderia o foco a cada arraste.
    e.preventDefault();
    void drag();
  });
}

/** Ao soltar, a barra volta para a área livre, em vez de ficar embaixo do Dock ou fora da tela. */
async function drag(): Promise<void> {
  dragging = true;
  try {
    await getCurrentWindow().startDragging();
    dragged = (await dragEnded()) || dragged;
  } catch (err) {
    // Sem saber se ela se moveu, vale ler a posição de novo.
    dragged = true;
    console.warn('[OpenDive] Não foi possível acompanhar o arraste:', err);
  } finally {
    dragging = false;
  }
  if (lastHeight && !inSettings) await fitBar(lastHeight);
}

/** Sem tela atual, a barra está fora de todas: quem tirou o monitor externo a deixou lá. */
async function reachableMonitor(): Promise<Monitor | null> {
  return (await currentMonitor()) ?? (await primaryMonitor()) ?? (await availableMonitors())[0] ?? null;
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

/** Mantém a barra inteira na tela: perto do topo, ela cresce para baixo. */
export function placeInside(at: Anchor, height: number, area: Area): { x: number; y: number } {
  const x = Math.min(Math.max(at.x, area.left - FRAME), area.right - BAR_WIDTH + FRAME);
  const bottom = Math.min(at.bottom, area.bottom + FRAME);
  return { x, y: Math.max(bottom - height, area.top - FRAME) };
}

export interface Frame {
  x: number;
  y: number;
  width: number;
  height: number;
}

/** Quanto pode ficar coberto sem atrapalhar. Os botões de um painel ficam na beirada dele. */
const TOLERATED = 0.02;

/**
 * Onde a barra menos cobre a janela em que o OpenDive está trabalhando. Só sai do lugar da pessoa
 * quando isso ajuda de verdade: com uma janela que ocupa a tela toda, fica onde está.
 */
export function stepAside(home: { x: number; y: number }, height: number, area: Area, work: Frame): { x: number; y: number } {
  const covered = (spot: { x: number; y: number }) => {
    const [x, y] = [spot.x + FRAME, spot.y + FRAME];
    const [w, h] = [BAR_WIDTH - FRAME * 2, height - FRAME * 2];
    const across = Math.min(x + w, work.x + work.width) - Math.max(x, work.x);
    const down = Math.min(y + h, work.y + work.height) - Math.max(y, work.y);
    // Um painel pequeno quase todo coberto pesa tanto quanto a barra toda sobre uma janela grande.
    return (Math.max(across, 0) * Math.max(down, 0)) / Math.min(w * h, work.width * work.height);
  };
  const now = covered(home);
  if (now <= TOLERATED) return home;
  const left = area.left - FRAME;
  const right = area.right - BAR_WIDTH + FRAME;
  const top = area.top - FRAME;
  const bottom = area.bottom - height + FRAME;
  const spots = [home.x, left, right].flatMap((x) => [home.y, top, bottom].map((y) => ({ x, y })));
  const far = (s: { x: number; y: number }) => Math.hypot(s.x - home.x, s.y - home.y);
  const best = spots.reduce((a, b) => {
    const gain = covered(a) - covered(b);
    return gain > 0.02 || (Math.abs(gain) <= 0.02 && far(b) < far(a)) ? b : a;
  });
  return covered(best) < now / 2 ? best : home;
}

/** A janela em uso durante a tarefa. Depois dela, a barra volta para onde a pessoa a deixou. */
let work: Frame | null = null;
let lastHeight = 0;

export function workOn(frame: Frame | null): void {
  if (JSON.stringify(frame) === JSON.stringify(work)) return;
  work = frame;
  if (lastHeight) void fitBar(lastHeight);
}

function savedAnchor(): Anchor | null {
  try {
    const saved = JSON.parse(localStorage.getItem(PLACE_KEY) ?? 'null') as Anchor | null;
    return saved && Number.isFinite(saved.x) && Number.isFinite(saved.bottom) ? saved : null;
  } catch {
    return null;
  }
}

/**
 * Lê a posição só depois de um arraste. Ler sempre misturaria a posição antiga com uma troca
 * de tamanho que o sistema ainda não terminou.
 */
async function currentAnchor(area: Area | null): Promise<Anchor | null> {
  if (anchor && dragged) {
    // Quem arrastou escolheu o lugar: ela não sai mais dali nesta janela.
    work = null;
    const win = getCurrentWindow();
    const pos = (await win.outerPosition()).toLogical(await win.scaleFactor());
    anchor = { x: pos.x, bottom: pos.y + barHeight };
    // A posição guardada vale para a próxima abertura, então nunca pode ser fora da tela.
    if (area) {
      const spot = placeInside(anchor, barHeight, area);
      anchor = { x: spot.x, bottom: spot.y + barHeight };
    }
    localStorage.setItem(PLACE_KEY, JSON.stringify(anchor));
  }
  dragged = false;
  anchor ??= savedAnchor();
  if (!anchor && area) {
    anchor = { x: (area.left + area.right - BAR_WIDTH) / 2, bottom: area.bottom };
  }
  return anchor;
}

/**
 * Mede a barra inteira e, enquanto a janela ainda é menor que ela, encolhe só a conversa.
 * Sem isto, o topo da barra ficaria cortado até o sistema aumentar a janela.
 */
export function holdToWindow(bar: HTMLElement): number {
  const list = bar.querySelector<HTMLElement>('.chat-list');
  bar.style.removeProperty('--room');
  const height = bar.offsetHeight;
  const excess = height + FRAME * 2 - window.innerHeight;
  if (list && excess > 0) {
    const wasAtEnd = list.scrollHeight - list.scrollTop - list.clientHeight < 40;
    bar.style.setProperty('--room', `${Math.max(list.offsetHeight - excess, 0)}px`);
    if (wasAtEnd) list.scrollTop = list.scrollHeight;
  }
  return height;
}

/**
 * Ajusta a janela à altura da barra. A base fica parada e a conversa cresce para cima,
 * então o campo de texto não sai do lugar.
 */
export function fitBar(contentHeight: number): Promise<void> {
  if (!isTauriRuntime()) return Promise.resolve();
  lastHeight = contentHeight;
  if (dragging) return Promise.resolve();
  return enqueue(async () => {
    const monitor = await reachableMonitor();
    const area = monitor && areaOf(monitor);
    const at = await currentAnchor(area);
    barHeight = Math.ceil(contentHeight) + FRAME * 2;
    const home = at && area && placeInside(at, barHeight, area);
    const spot = home && area ? (work ? stepAside(home, barHeight, area, work) : home) : at && { x: at.x, y: at.bottom - barHeight };
    await placeBar(BAR_WIDTH, barHeight, spot);
  });
}

/** Abre os ajustes no lugar da barra e guarda onde ela estava. */
export function openSettingsFrame(): Promise<void> {
  inSettings = true;
  if (!isTauriRuntime()) return Promise.resolve();
  return enqueue(async () => {
    const monitor = await reachableMonitor();
    const area = monitor && areaOf(monitor);
    await currentAnchor(area);
    // Sem isto, os ajustes cobririam o painel de permissões do macOS que eles mesmos abrem.
    await getCurrentWindow().setAlwaysOnTop(false);
    await placeBar(
      SETTINGS_SIZE.width,
      SETTINGS_SIZE.height,
      area && {
        x: (area.left + area.right - SETTINGS_SIZE.width) / 2,
        y: (area.top + area.bottom - SETTINGS_SIZE.height) / 2,
      }
    );
  });
}

/** Devolve a janela à barra, sem confundir um arraste dos ajustes com um arraste dela. */
export function closeSettingsFrame(): void {
  inSettings = false;
  dragged = false;
  if (isTauriRuntime()) void enqueue(() => getCurrentWindow().setAlwaysOnTop(true));
}

export async function hideBar(): Promise<void> {
  if (isTauriRuntime()) await getCurrentWindow().hide();
}
