import { StrictMode, useEffect, useState } from 'react';
import { createRoot } from 'react-dom/client';
import './styles/base.css';
import './styles/overlay.css';
import { OverlayCanvas } from './components/OverlayCanvas';
import { Pointer, type Point } from './components/Pointer';
import { subscribeOverlaySync, subscribePointer } from './lib/tauriBridge';
import type { OverlayAnnotation } from './types/opendive';

function OverlayApp() {
  const [annotations, setAnnotations] = useState<OverlayAnnotation[]>([]);
  const [viewport, setViewport] = useState<{ width: number; height: number }>(() => ({
    width: window.innerWidth || 1440,
    height: window.innerHeight || 900,
  }));

  const [pointer, setPointer] = useState<Point | null>(null);
  useEffect(() => {
    const listening = subscribePointer(setPointer);
    return () => void listening.then((end) => end());
  }, []);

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
    <>
      <OverlayCanvas
        annotations={annotations}
        sourceWidth={viewport.width}
        sourceHeight={viewport.height}
      />
      <Pointer at={pointer} />
    </>
  );
}

createRoot(document.getElementById('overlay-root')!).render(
  <StrictMode>
    <OverlayApp />
  </StrictMode>
);
