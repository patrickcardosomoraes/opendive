import {
  currentMonitor,
  getCurrentWindow,
  LogicalPosition,
  LogicalSize,
} from '@tauri-apps/api/window';
import { isTauriRuntime } from './tauriBridge';

/** Margem transparente em volta da barra, onde a sombra é desenhada. Igual a --frame no CSS. */
const FRAME = 24;
const BAR_WIDTH = 600 + FRAME * 2;
const SETTINGS_SIZE = { width: 820, height: 620 };
/** Distância da base da tela quando o sistema não informa a área útil (altura comum do Dock). */
const DOCK_FALLBACK = 88;

/** Onde fica a base da barra. Só muda quando a pessoa arrasta. */
let anchor: { x: number; bottom: number } | null = null;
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

if (isTauriRuntime()) {
  document.addEventListener('mousedown', (e) => {
    if ((e.target as Element).closest('[data-tauri-drag-region]')) dragged = true;
  });
}

/**
 * Lê a posição só depois de um arraste. Ler sempre misturaria a posição antiga com uma troca
 * de tamanho que o sistema ainda não terminou.
 */
async function currentAnchor() {
  if (anchor && dragged) {
    const win = getCurrentWindow();
    const pos = (await win.outerPosition()).toLogical(await win.scaleFactor());
    anchor = { x: pos.x, bottom: pos.y + barHeight };
  }
  dragged = false;
  anchor ??= await defaultAnchor();
  return anchor;
}

async function defaultAnchor() {
  const monitor = await currentMonitor();
  if (!monitor) return null;
  const scale = monitor.scaleFactor;
  const pos = monitor.position.toLogical(scale);
  const size = monitor.size.toLogical(scale);
  const area = monitor.workArea;
  const bottom = area
    ? area.position.toLogical(scale).y + area.size.toLogical(scale).height
    : pos.y + size.height - DOCK_FALLBACK;
  return { x: pos.x + (size.width - BAR_WIDTH) / 2, bottom };
}

/**
 * Ajusta a janela à altura da barra. A base fica parada e a barra cresce para cima,
 * então o campo de texto não sai do lugar quando a tarefa começa.
 */
export function fitBar(contentHeight: number): Promise<void> {
  if (!isTauriRuntime()) return Promise.resolve();
  return enqueue(async () => {
    const win = getCurrentWindow();
    const at = await currentAnchor();
    barHeight = Math.ceil(contentHeight) + FRAME * 2;
    await win.setAlwaysOnTop(true);
    await win.setSize(new LogicalSize(BAR_WIDTH, barHeight));
    if (at) await win.setPosition(new LogicalPosition(at.x, at.bottom - barHeight));
  });
}

/** Abre os ajustes no lugar da barra e guarda onde ela estava. */
export function openSettingsFrame(): Promise<void> {
  if (!isTauriRuntime()) return Promise.resolve();
  return enqueue(async () => {
    const win = getCurrentWindow();
    await currentAnchor();
    // Sem isto, os ajustes cobririam o painel de permissões do macOS que eles mesmos abrem.
    await win.setAlwaysOnTop(false);
    await win.setSize(new LogicalSize(SETTINGS_SIZE.width, SETTINGS_SIZE.height));
    const monitor = await currentMonitor();
    if (monitor) {
      const pos = monitor.position.toLogical(monitor.scaleFactor);
      const size = monitor.size.toLogical(monitor.scaleFactor);
      await win.setPosition(
        new LogicalPosition(
          pos.x + (size.width - SETTINGS_SIZE.width) / 2,
          pos.y + (size.height - SETTINGS_SIZE.height) / 2
        )
      );
    }
  });
}

/** Devolve a janela à barra, sem confundir um arraste dos ajustes com um arraste dela. */
export function closeSettingsFrame(): void {
  dragged = false;
}

export async function hideBar(): Promise<void> {
  if (isTauriRuntime()) await getCurrentWindow().hide();
}
