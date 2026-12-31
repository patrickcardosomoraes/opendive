import { describe, expect, it } from 'vitest';
import { isHandle, placeInside } from '../lib/windowFrame';

const area = { left: 0, top: 25, right: 1440, bottom: 820 };

describe('posição da barra', () => {
  it('cresce para cima com a base parada', () => {
    expect(placeInside({ x: 400, bottom: 800 }, 200, area)).toEqual({ x: 400, y: 600 });
    expect(placeInside({ x: 400, bottom: 800 }, 420, area)).toEqual({ x: 400, y: 380 });
  });

  it('perto do topo, cresce para baixo em vez de sair da tela', () => {
    expect(placeInside({ x: 400, bottom: 200 }, 420, area).y).toBe(1);
  });

  it('volta para dentro quando a tela ficou menor', () => {
    const spot = placeInside({ x: 2600, bottom: 1400 }, 200, area);
    expect(spot.x).toBeLessThan(area.right);
    expect(spot.y + 200).toBeLessThanOrEqual(area.bottom + 24);
  });

  it('arrasta por qualquer área que não se usa com o mouse', () => {
    document.body.innerHTML =
      '<div id="livre"><button><i id="icone"></i></button><textarea id="campo"></textarea><p data-text id="fala"></p></div>';
    const handle = (id: string) => isHandle(document.getElementById(id));
    expect(handle('livre')).toBe(true);
    expect(['icone', 'campo', 'fala'].map(handle)).toEqual([false, false, false]);
  });
});
