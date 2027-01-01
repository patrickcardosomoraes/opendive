import { useEffect, useRef, useState } from 'react';

export interface Point {
  x: number;
  y: number;
}

/** De onde ela entra, em relação ao botão: chega de baixo, como quem vem da barra. */
const ENTRY = { x: 64, y: 84 };

/**
 * A setinha do OpenDive: mostra onde ele age em um app que está atrás. Não é o mouse da pessoa, que
 * não sai do lugar, e por isso tem outra forma e outra cor. A ponta fica no centro do botão.
 */
export function Pointer({ at }: { at: Point | null }) {
  const [place, setPlace] = useState<Point | null>(null);
  const [shown, setShown] = useState(false);
  const wasShown = useRef(false);

  useEffect(() => {
    if (!at) {
      wasShown.current = false;
      setShown(false);
      return;
    }
    if (wasShown.current) {
      setPlace(at);
      return;
    }
    // Primeiro ela aparece ao lado, sem deslizar, e só então vai até o botão.
    wasShown.current = true;
    setShown(false);
    setPlace({ x: at.x + ENTRY.x, y: at.y + ENTRY.y });
    const frame = setTimeout(() => {
      setShown(true);
      setPlace(at);
    }, 24);
    return () => clearTimeout(frame);
  }, [at]);

  if (!place) return null;
  return (
    <div className="pointer" data-shown={shown} style={{ translate: `${place.x}px ${place.y}px` }}>
      {/* Uma onda no ponto em que ele aperta, a cada botão. */}
      {shown && at && <i key={`${at.x} ${at.y}`} className="pointer-press" />}
      <svg width="38" height="42" viewBox="0 0 38 42" aria-hidden="true">
        <path d="M3 3 L30.5 14.2 C32.6 15.1 32.5 17.9 30.3 18.5 L19.8 21.6 C19 21.8 18.4 22.4 18.1 23.2 L14.2 33.3 C13.4 35.4 10.5 35.3 9.8 33.2 Z" />
        <circle cx="26.5" cy="29.5" r="5" />
      </svg>
    </div>
  );
}
