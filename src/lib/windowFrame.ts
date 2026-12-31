import { currentMonitor, getCurrentWindow, type Monitor } from '@tauri-apps/api/window';
import { isTauriRuntime, placeBar } from './tauriBridge';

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
    dragged = true;
    void getCurrentWindow().startDragging();
  });
}

function areaOf(monitor: Monitor): Area {
  const scale = monitor.scaleFactor;
  const pos = monitor.position.toLogical(scale);
  const size = monitor.size.toLogical(scale);
  const work = monitor.workArea;
  const top = work ? work.position.toLogical(scale).y : pos.y;
  return {
    left: pos.x,
    right: pos.x + size.width,
    top,
    bottom: work ? top + work.size.toLogical(scale).height : pos.y + size.height - DOCK_FALLBACK,
  };
}

/** Mantém a barra inteira na tela: perto do topo, ela cresce para baixo. */
export function placeInside(at: Anchor, height: number, area: Area): { x: number; y: number } {
  const x = Math.min(Math.max(at.x, area.left - FRAME), area.right - BAR_WIDTH + FRAME);
  const bottom = Math.min(at.bottom, area.bottom + FRAME);
  return { x, y: Math.max(bottom - height, area.top - FRAME) };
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
    const win = getCurrentWindow();
    const pos = (await win.outerPosition()).toLogical(await win.scaleFactor());
    anchor = { x: pos.x, bottom: pos.y + barHeight };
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
  return enqueue(async () => {
    const monitor = await currentMonitor();
    const area = monitor && areaOf(monitor);
    const at = await currentAnchor(area);
    barHeight = Math.ceil(contentHeight) + FRAME * 2;
    const spot = at && area ? placeInside(at, barHeight, area) : at && { x: at.x, y: at.bottom - barHeight };
    await placeBar(BAR_WIDTH, barHeight, spot);
  });
}

/** Abre os ajustes no lugar da barra e guarda onde ela estava. */
export function openSettingsFrame(): Promise<void> {
  if (!isTauriRuntime()) return Promise.resolve();
  return enqueue(async () => {
    const monitor = await currentMonitor();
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
  dragged = false;
  if (isTauriRuntime()) void enqueue(() => getCurrentWindow().setAlwaysOnTop(true));
}

export async function hideBar(): Promise<void> {
  if (isTauriRuntime()) await getCurrentWindow().hide();
}
