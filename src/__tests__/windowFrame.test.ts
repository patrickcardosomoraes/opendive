import { describe, expect, it } from 'vitest';
import { firstSpot, isHandle, layoutAt, SHEET, stepAside, type Area } from '../lib/windowFrame';

/** O MacBook Air dele, com a barra de menus e o Dock na direita. */
const area: Area = { left: 0, top: 33, right: 1396, bottom: 956 };
const visible = (spot: { x: number; y: number }, width: number, height: number) => {
  const at = layoutAt(spot, area);
  const left = at.x + 24 + Math.max(0, Math.min(at.center - width / 2, 470 - width));
  const top = at.side === 'down' ? at.y + 24 : at.y + SHEET.height - 24 - height;
  return { left, top, right: left + width, bottom: top + height };
};
const CORNERS = [
  { x: -50, y: -50 },
  { x: 3000, y: -50 },
  { x: -50, y: 3000 },
  { x: 3000, y: 3000 },
  { x: 700, y: 480 },
];

describe('posição da barra', () => {
  it('fica inteira na área livre em qualquer canto, parada, aberta ou com notas', () => {
    for (const spot of CORNERS) {
      for (const [w, h] of [[206, 40], [470, 76], [316, layoutAt(spot, area).room]]) {
        const box = visible(spot, w, h);
        expect(box.left).toBeGreaterThanOrEqual(area.left);
        expect(box.right).toBeLessThanOrEqual(area.right);
        expect(box.top).toBeGreaterThanOrEqual(area.top);
        expect(box.bottom).toBeLessThanOrEqual(area.bottom);
      }
    }
  });

  it('abre as notas para o lado livre', () => {
    expect(layoutAt({ x: 700, y: 60 }, area).side).toBe('down');
    expect(layoutAt({ x: 700, y: 900 }, area).side).toBe('up');
    // Uma nota nunca passa por cima da barra: sobra espaço para ela em qualquer altura.
    for (let y = 40; y < 950; y += 10) expect(layoutAt({ x: 700, y }, area).room).toBeGreaterThan(400);
  });

  it('não sai do lugar quando a barra cresce ou uma nota abre', () => {
    const at = { x: 700, y: 200 };
    expect(visible(at, 206, 40).top).toBe(visible(at, 470, 76).top);
    const low = { x: 700, y: 800 };
    expect(visible(low, 206, 40).bottom).toBe(visible(low, 470, 76).bottom);
  });

  it('começa sem cobrir o endereço do navegador nem o meio da página', () => {
    const spot = firstSpot(area);
    // Abas, endereço e favoritos do Chrome em tela cheia ocupam cerca de 115 px.
    expect(visible(spot, 206, 40).top).toBeGreaterThan(area.top + 90);
    expect(visible(spot, 316, 200).left).toBeGreaterThan(area.right * 0.7);
    expect(layoutAt(spot, area).side).toBe('down');
  });

  it('sai da frente do painel em que vai clicar, e só quando ajuda', () => {
    // Caso real de 31/12: a barra cobria os botões do painel de salvar.
    const panel = { x: 262, y: 200, width: 411, height: 240 };
    const box = visible(stepAside({ x: 450, y: 400 }, area, panel), 340, 200);
    const clear = box.left >= 673 || box.right <= 262 || box.top >= 440 || box.bottom <= 200;
    expect(clear).toBe(true);
    const home = { x: 450, y: 400 };
    expect(stepAside(home, area, { x: 900, y: 100, width: 300, height: 200 })).toEqual(home);
    expect(stepAside(home, area, { x: 0, y: 33, width: 1396, height: 923 })).toEqual(home);
    // Uma janela de navegador ocupa quase tudo: sair só trocaria o que fica coberto.
    expect(stepAside(home, area, { x: 60, y: 60, width: 1100, height: 780 })).toEqual(home);
    // Já fora do caminho, não vai e volta a cada janela nova.
    const aside = stepAside(home, area, panel);
    expect(stepAside(home, area, { ...panel, x: panel.x + 5 }, aside)).toEqual(aside);
  });

  it('arrasta por qualquer área que não se usa com o mouse', () => {
    document.body.innerHTML =
      '<div id="livre"><button><i id="icone"></i></button><textarea id="campo"></textarea><p data-text id="fala"></p></div>';
    const handle = (id: string) => isHandle(document.getElementById(id));
    expect(handle('livre')).toBe(true);
    expect(['icone', 'campo', 'fala'].map(handle)).toEqual([false, false, false]);
  });
});
