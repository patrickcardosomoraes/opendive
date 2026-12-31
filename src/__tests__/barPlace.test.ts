import { beforeEach, describe, expect, it, vi } from 'vitest';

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

vi.mock('../lib/tauriBridge', () => ({ isTauriRuntime: () => true, placeBar }));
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
const lastSpot = () => placeBar.mock.lastCall![2]!;
const isOnMacbook = () => {
  const [width, height, spot] = placeBar.mock.lastCall!;
  return spot!.x >= -24 && spot!.x + width <= 1470 + 24 && spot!.y >= 33 - 24 && spot!.y + height <= 886 + 24;
};

describe('a barra nunca some', () => {
  beforeEach(() => {
    localStorage.clear();
    placeBar.mockClear();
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

  it('não guarda uma posição fora da tela depois de um arraste', async () => {
    screens.current = macbook;
    const { fitBar } = await open();
    await fitBar(200);
    document.body.dispatchEvent(new MouseEvent('mousedown', { bubbles: true, button: 0 }));
    screens.position = { x: 1400, y: 2000 };
    await fitBar(200);
    const saved = JSON.parse(localStorage.getItem('opendive.place')!);
    expect(saved.bottom).toBeLessThanOrEqual(886 + 24);
    expect(saved.x + 548).toBeLessThanOrEqual(1470 + 24);
  });
});
