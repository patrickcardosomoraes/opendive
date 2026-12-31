import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { Frame } from '../lib/windowFrame';

const at = <T extends object>(value: T) => ({ ...value, toLogical: () => value });
const monitor = (x: number, y: number, width: number, height: number) => ({
  scaleFactor: 1,
  position: at({ x, y }),
  size: at({ width, height }),
  workArea: { position: at({ x, y }), size: at({ width, height }) },
});
const macbook = monitor(0, 33, 1470, 853);
const external = monitor(0, 956, 1920, 1080);

const screens = { current: null as ReturnType<typeof monitor> | null, position: { x: 0, y: 0 } };
const placeBar = vi.fn<(w: number, h: number, spot: { x: number; y: number } | null) => Promise<void>>(async () => {});

/** Fica pendente enquanto a pessoa segura a barra. */
let release: (moved: boolean) => void = () => {};
const dragEnded = () => new Promise<boolean>((done) => (release = done));

vi.mock('../lib/tauriBridge', () => ({ isTauriRuntime: () => true, placeBar, dragEnded: () => dragEnded() }));
vi.mock('@tauri-apps/api/window', () => ({
  currentMonitor: async () => screens.current,
  primaryMonitor: async () => macbook,
  availableMonitors: async () => [macbook],
  getCurrentWindow: () => ({
    startDragging: async () => {},
    outerPosition: async () => at(screens.position),
    scaleFactor: async () => 1,
  }),
}));

async function open() {
  vi.resetModules();
  return import('../lib/windowFrame');
}
const ignored = () => {};
async function dragTo(position: { x: number; y: number }) {
  placeBar.mockClear();
  release = ignored;
  document.body.dispatchEvent(new MouseEvent('mousedown', { bubbles: true, button: 0 }));
  await vi.waitFor(() => expect(release).not.toBe(ignored));
  screens.position = position;
  release(true);
  await vi.waitFor(() => expect(placeBar).toHaveBeenCalled());
}
const lastSpot = () => placeBar.mock.lastCall![2]!;
const isOnMacbook = () => {
  const [width, height, spot] = placeBar.mock.lastCall!;
  return spot!.x >= -24 && spot!.x + width <= 1470 + 24 && spot!.y >= 33 - 24 && spot!.y + height <= 886 + 24;
};

describe('a barra nunca some', () => {
  beforeEach(() => {
    localStorage.clear();
    placeBar.mockClear();
    release = ignored;
  });

  it('volta para a tela principal quando a posição guardada está fora de todas', async () => {
    localStorage.setItem('opendive.place', JSON.stringify({ x: 773, bottom: 1609 }));
    screens.current = null;
    const { fitBar } = await open();
    await fitBar(451);
    expect(isOnMacbook()).toBe(true);
  });

  it('volta quando o monitor em que ela estava é desligado', async () => {
    localStorage.setItem('opendive.place', JSON.stringify({ x: 773, bottom: 1609 }));
    screens.current = external;
    const { fitBar } = await open();
    await fitBar(451);
    expect(lastSpot().y).toBeGreaterThan(956);
    screens.current = null;
    await fitBar(300);
    expect(isOnMacbook()).toBe(true);
  });

  it('não para embaixo de um Dock na lateral, nem quando se afasta', async () => {
    // Caso real de 31/12: Dock à direita, e a barra se afastou para baixo dele.
    screens.current = { ...macbook, workArea: { position: at({ x: 0, y: 33 }), size: at({ width: 1396, height: 923 }) } };
    localStorage.setItem('opendive.place', JSON.stringify({ x: 1300, bottom: 900 }));
    const { fitBar, workOn } = await open();
    const visibleRight = () => lastSpot().x + 548 - 24;
    await fitBar(300);
    expect(visibleRight()).toBeLessThanOrEqual(1396);
    const window: Frame = { x: 100, y: 200, width: 900, height: 700 };
    workOn(window);
    await fitBar(300);
    expect(visibleRight()).toBeLessThanOrEqual(1396);
  });

  it('volta para a área livre quando é solta em cima do Dock', async () => {
    // Caso real de 31/12: ela ficou parte embaixo do Dock e parte fora da tela, com Enviar escondido.
    screens.current = { ...macbook, workArea: { position: at({ x: 0, y: 33 }), size: at({ width: 1396, height: 923 }) } };
    const { fitBar } = await open();
    await fitBar(300);
    placeBar.mockClear();
    document.body.dispatchEvent(new MouseEvent('mousedown', { bubbles: true, button: 0 }));
    await vi.waitFor(() => expect(release).not.toBe(ignored));
    screens.position = { x: 1180, y: 500 };
    // Enquanto ela segura, nem uma resposta nova tira a barra da mão.
    await fitBar(420);
    expect(placeBar).not.toHaveBeenCalled();
    release(true);
    await vi.waitFor(() => expect(placeBar).toHaveBeenCalled());
    expect(lastSpot().x + 548 - 24).toBeLessThanOrEqual(1396);
    expect(lastSpot().y + 420 + 48).toBeLessThanOrEqual(956 + 24);
  });

  it('não guarda uma posição fora da tela depois de um arraste', async () => {
    screens.current = macbook;
    const { fitBar } = await open();
    await fitBar(200);
    await dragTo({ x: 1400, y: 2000 });
    const saved = JSON.parse(localStorage.getItem('opendive.place')!);
    expect(saved.bottom).toBeLessThanOrEqual(886 + 24);
    expect(saved.x + 548).toBeLessThanOrEqual(1470 + 24);
  });
});
