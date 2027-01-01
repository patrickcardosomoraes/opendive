import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { Frame } from '../lib/windowFrame';

const at = <T extends object>(value: T) => ({ ...value, toLogical: () => value });
const monitor = (x: number, y: number, width: number, height: number, work = { x, y, width, height }) => ({
  scaleFactor: 1,
  position: at({ x, y }),
  size: at({ width, height }),
  workArea: { position: at({ x: work.x, y: work.y }), size: at({ width: work.width, height: work.height }) },
});
const macbook = monitor(0, 0, 1470, 956, { x: 0, y: 33, width: 1470, height: 853 });
/** O Dock dele fica na direita. */
const dockRight = monitor(0, 0, 1470, 956, { x: 0, y: 33, width: 1396, height: 923 });
const external = monitor(0, 956, 1920, 1080);

const screens = { all: [macbook], position: { x: 0, y: 0 } };
type Spot = { x: number; y: number };
const placeBar = vi.fn<(w: number, h: number, spot: Spot | null, glide: boolean) => Promise<void>>(async () => {});

/** Fica pendente enquanto a pessoa segura a barra. */
let release: (moved: boolean) => void = () => {};
const dragBar = () => new Promise<boolean>((done) => (release = done));

vi.mock('../lib/tauriBridge', () => ({
  isTauriRuntime: () => true,
  placeBar,
  drawBlocks: async () => true,
  dragBar: () => dragBar(),
}));
vi.mock('@tauri-apps/api/window', () => ({
  currentMonitor: async () => screens.all[0],
  primaryMonitor: async () => screens.all[0],
  availableMonitors: async () => screens.all,
  getCurrentWindow: () => ({ outerPosition: async () => at(screens.position), scaleFactor: async () => 1 }),
}));

async function open() {
  vi.resetModules();
  return import('../lib/windowFrame');
}
const ignored = () => {};
async function hold() {
  release = ignored;
  document.body.dispatchEvent(new MouseEvent('mousedown', { bubbles: true, button: 0 }));
  await vi.waitFor(() => expect(release).not.toBe(ignored));
}
/** A barra parada na tela, pelo que foi pedido ao sistema e ao CSS. */
const bar = () => {
  const spot = placeBar.mock.lastCall![2]!;
  const center = parseFloat(document.documentElement.style.getPropertyValue('--center'));
  const top = document.documentElement.dataset.side === 'down' ? spot.y + 24 : spot.y + 640 - 24 - 40;
  return { left: spot.x + 24 + center - 103, right: spot.x + 24 + center + 103, top, bottom: top + 40 };
};
const isOn = (area: { x: number; y: number; width: number; height: number }) => {
  const b = bar();
  return b.left >= area.x && b.right <= area.x + area.width && b.top >= area.y && b.bottom <= area.y + area.height;
};
const LAPTOP = { x: 0, y: 33, width: 1470, height: 853 };
const BESIDE_DOCK = { x: 0, y: 33, width: 1396, height: 923 };

describe('a barra nunca some', () => {
  beforeEach(() => {
    localStorage.clear();
    placeBar.mockClear();
    release = ignored;
    screens.all = [macbook];
  });

  it('volta para a tela principal quando a posição guardada está fora de todas', async () => {
    localStorage.setItem('opendive.spot', JSON.stringify({ x: 1040, y: 1300 }));
    const { settle } = await open();
    await settle();
    expect(isOn(LAPTOP)).toBe(true);
  });

  it('volta quando o monitor em que ela estava é desligado', async () => {
    localStorage.setItem('opendive.spot', JSON.stringify({ x: 1040, y: 1300 }));
    screens.all = [macbook, external];
    const { settle } = await open();
    await settle();
    expect(isOn({ x: 0, y: 956, width: 1920, height: 1080 })).toBe(true);
    screens.all = [macbook];
    await settle();
    expect(isOn(LAPTOP)).toBe(true);
  });

  it('não para embaixo de um Dock na lateral, nem quando se afasta', async () => {
    // Caso real de 31/12: Dock à direita, e a barra se afastou para baixo dele.
    screens.all = [dockRight];
    localStorage.setItem('opendive.spot', JSON.stringify({ x: 1440, y: 900 }));
    const { settle, workOn } = await open();
    await settle();
    expect(isOn(BESIDE_DOCK)).toBe(true);
    const window: Frame = { x: 100, y: 200, width: 900, height: 700 };
    workOn(window);
    await settle();
    expect(isOn(BESIDE_DOCK)).toBe(true);
  });

  it('volta para a área livre quando é solta em cima do Dock, e lembra o lugar', async () => {
    // Caso real de 31/12: ela ficou parte embaixo do Dock e parte fora da tela, com Enviar escondido.
    screens.all = [dockRight];
    const { settle } = await open();
    await settle();
    await hold();
    placeBar.mockClear();
    screens.position = { x: 1180, y: 700 };
    // Enquanto ela segura, nem uma nota nova tira a barra da mão.
    await settle();
    expect(placeBar).not.toHaveBeenCalled();
    release(true);
    await vi.waitFor(() => expect(placeBar).toHaveBeenCalled());
    expect(isOn(BESIDE_DOCK)).toBe(true);

    const left = bar();
    const next = await open();
    await next.settle();
    expect(bar()).toEqual(left);
  });

  it('um toque sem arrastar abre a barra e não muda o lugar dela', async () => {
    const { settle, BAR_CLICK } = await open();
    await settle();
    const clicked = vi.fn();
    document.body.addEventListener(BAR_CLICK, clicked, { once: true });
    await hold();
    placeBar.mockClear();
    release(false);
    await vi.waitFor(() => expect(clicked).toHaveBeenCalled());
    expect(placeBar).not.toHaveBeenCalled();
    expect(localStorage.getItem('opendive.spot')).toBeNull();
  });
});
