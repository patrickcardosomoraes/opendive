import { StrictMode, useEffect, useState } from 'react';
import { createRoot } from 'react-dom/client';
import './styles/tokens.css';
import { OverlayCanvas } from './components/OverlayCanvas';
import { subscribeOverlaySync } from './lib/tauriBridge';
import type { OverlayAnnotation } from './types/opendive';

function OverlayApp() {
  const [annotations, setAnnotations] = useState<OverlayAnnotation[]>([]);
  const [message, setMessage] = useState<string | null>(null);
  const [viewport, setViewport] = useState<{ width: number; height: number }>(() => ({
    width: window.innerWidth || 1440,
    height: window.innerHeight || 900,
  }));

  useEffect(() => {
    const onResize = () => {
      if (window.innerWidth > 0 && window.innerHeight > 0) {
        setViewport({ width: window.innerWidth, height: window.innerHeight });
      }
    };
    window.addEventListener('resize', onResize);

    let cancelled = false;
    let unlisten: (() => void) | undefined;
    subscribeOverlaySync((payload) => {
      if (cancelled) return;
      setAnnotations(payload.annotations ?? []);
      setMessage(payload.message ?? null);
      if (payload.sourceWidth && payload.sourceHeight) {
        setViewport({ width: payload.sourceWidth, height: payload.sourceHeight });
      } else if (window.innerWidth > 0 && window.innerHeight > 0) {
        setViewport({ width: window.innerWidth, height: window.innerHeight });
      }
    }).then((fn) => {
      if (cancelled) {
        fn();
      } else {
        unlisten = fn;
      }
    });
    return () => {
      cancelled = true;
      window.removeEventListener('resize', onResize);
      unlisten?.();
    };
  }, []);

  return (
    <OverlayCanvas
      annotations={annotations}
      message={message}
      sourceWidth={viewport.width}
      sourceHeight={viewport.height}
    />
  );
}

createRoot(document.getElementById('overlay-root')!).render(
  <StrictMode>
    <OverlayApp />
  </StrictMode>
);
