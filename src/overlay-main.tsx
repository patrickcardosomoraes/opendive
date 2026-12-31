import { StrictMode, useEffect, useState } from 'react';
import { createRoot } from 'react-dom/client';
import './styles/tokens.css';
import { OverlayCanvas } from './components/OverlayCanvas';
import { subscribeOverlaySync } from './lib/tauriBridge';
import type { OverlayAnnotation } from './types/opendive';

function OverlayApp() {
  const [annotations, setAnnotations] = useState<OverlayAnnotation[]>([]);
  const [message, setMessage] = useState<string | null>(null);

  useEffect(() => {
    let cancelled = false;
    let unlisten: (() => void) | undefined;
    subscribeOverlaySync((payload) => {
      if (cancelled) return;
      setAnnotations(payload.annotations ?? []);
      setMessage(payload.message ?? null);
    }).then((fn) => {
      if (cancelled) {
        fn();
      } else {
        unlisten = fn;
      }
    });
    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, []);

  return (
    <OverlayCanvas
      annotations={annotations}
      message={message}
      sourceWidth={window.innerWidth || 1440}
      sourceHeight={window.innerHeight || 900}
    />
  );
}

createRoot(document.getElementById('overlay-root')!).render(
  <StrictMode>
    <OverlayApp />
  </StrictMode>
);
