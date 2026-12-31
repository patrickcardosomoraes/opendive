import type { OverlayAnnotation, ScreenContext, SessionEvent } from '../types/opendive';
import { OverlayCanvas } from './OverlayCanvas';

interface SessionTimelineProps {
  events: SessionEvent[];
  screenContext: ScreenContext | null;
  overlayAnnotations: OverlayAnnotation[];
  overlayMessage: string | null;
  onRefreshScreen: () => void;
  onClearOverlay: () => void;
  onClearEvents: () => void;
}

export function SessionTimeline({
  events,
  screenContext,
  overlayAnnotations,
  overlayMessage,
  onRefreshScreen,
  onClearOverlay,
  onClearEvents,
}: SessionTimelineProps) {
  return (
    <div className="od-command-grid">
      <section className="od-panel" aria-labelledby="timeline-heading">
        <div className="od-panel-header">
          <div>
            <h2 id="timeline-heading" className="od-section-title">
              Fluxo de Execução em Tempo Real
            </h2>
            <p className="od-section-desc">
              Percepção híbrida (Accessibility Tree + visão), raciocínio do modelo e ações auditadas.
            </p>
          </div>
          {events.length > 0 && (
            <button type="button" className="od-btn od-btn-sm od-btn-ghost" onClick={onClearEvents}>
              Limpar histórico
            </button>
          )}
        </div>

        <div aria-live="polite" aria-atomic="false">
          {events.length === 0 ? (
            <div className="od-event-item">
              <div className="od-event-head">
                <span>Pronto para agir no seu Mac</span>
                <span className="od-badge od-badge-emerald">Aguardando</span>
              </div>
              <p className="od-event-body" style={{ margin: '4px 0 0' }}>
                Use um dos exemplos acima ou pressione <kbd>⌘</kbd>+<kbd>⇧</kbd>+<kbd>Space</kbd> de
                qualquer aplicativo para acionar o OpenDive por voz ou texto.
              </p>
            </div>
          ) : (
            <ol className="od-timeline">
              {events.map((ev, index) => (
                <li key={index} className="od-event-item">
                  {renderEvent(ev)}
                </li>
              ))}
            </ol>
          )}
        </div>
      </section>

      <aside className="od-panel" aria-labelledby="screen-preview-heading">
        <div className="od-panel-header">
          <div>
            <h2 id="screen-preview-heading" className="od-section-title">
              Contexto da Tela &amp; Overlay
            </h2>
            <p className="od-section-desc">
              {screenContext
                ? `${screenContext.activeApp} · ${screenContext.elements.length} controles mapeados`
                : 'Inspecione os controles detectados na janela ativa.'}
            </p>
          </div>
          <div className="od-row-gap">
            {overlayAnnotations.length > 0 && (
              <button
                type="button"
                className="od-btn od-btn-sm"
                onClick={onClearOverlay}
              >
                Limpar overlay
              </button>
            )}
            <button
              type="button"
              className="od-btn od-btn-sm"
              onClick={onRefreshScreen}
            >
              Capturar
            </button>
          </div>
        </div>

        <div className="od-screen-stage">
          <div className="od-mac-chrome">
            <div className="od-mac-dots" aria-hidden="true">
              <span className="od-mac-dot" />
              <span className="od-mac-dot" />
              <span className="od-mac-dot" />
            </div>
            <span>{screenContext?.windowTitle || 'Desktop do macOS'}</span>
            <span>
              {screenContext
                ? `${screenContext.screenWidth}×${screenContext.screenHeight}`
                : '1440×900'}
            </span>
          </div>

          <div style={{ position: 'relative', width: '100%', height: 'calc(100% - 24px)' }}>
            {screenContext?.elements.map((el) => {
              const left = (el.bounds.x / Math.max(1, screenContext.screenWidth)) * 100;
              const top = (el.bounds.y / Math.max(1, screenContext.screenHeight)) * 100;
              const width = (el.bounds.width / Math.max(1, screenContext.screenWidth)) * 100;
              const height = (el.bounds.height / Math.max(1, screenContext.screenHeight)) * 100;
              return (
                <div
                  key={el.id}
                  className="od-ax-box"
                  style={{
                    left: `${left}%`,
                    top: `${top}%`,
                    width: `${Math.max(width, 6)}%`,
                    height: `${Math.max(height, 5)}%`,
                  }}
                >
                  {el.title}
                </div>
              );
            })}

            <OverlayCanvas
              annotations={overlayAnnotations}
              message={overlayMessage}
              sourceWidth={screenContext?.screenWidth ?? 1440}
              sourceHeight={screenContext?.screenHeight ?? 900}
              embedded
            />
          </div>
        </div>

        {screenContext && screenContext.elements.length > 0 && (
          <div style={{ marginTop: 12 }}>
            <p className="od-hint" style={{ margin: '0 0 6px' }}>
              Elementos da Accessibility Tree prontos para clique exato:
            </p>
            <div className="od-row-gap">
              {screenContext.elements.slice(0, 6).map((el) => (
                <span key={el.id} className="od-badge">
                  {el.title}
                </span>
              ))}
            </div>
          </div>
        )}
      </aside>
    </div>
  );
}

function renderEvent(ev: SessionEvent) {
  switch (ev.kind) {
    case 'started':
      return (
        <>
          <div className="od-event-head">
            <span>Sessão iniciada · {ev.provider_name}</span>
            <span className="od-badge od-badge-emerald">{ev.mode}</span>
          </div>
          <div className="od-event-body">Objetivo: &ldquo;{ev.goal}&rdquo;</div>
        </>
      );
    case 'perceived':
      return (
        <>
          <div className="od-event-head">
            <span>Passo {ev.step} · Percepção de contexto</span>
            <span className="od-badge">{ev.elements_count} elementos AX</span>
          </div>
          <div className="od-event-body">
            Janela ativa: <strong>{ev.active_app}</strong> — {ev.window_title || 'Sem título'}
          </div>
          {ev.injection_warnings.length > 0 && (
            <div role="alert" className="od-badge od-badge-danger" style={{ marginTop: 6 }}>
              Alerta de Prompt Injection: {ev.injection_warnings.join('; ')}
            </div>
          )}
        </>
      );
    case 'planned':
      return (
        <>
          <div className="od-event-head">
            <span>Passo {ev.step} · Plano do modelo</span>
            <span className="od-badge od-badge-amber">{ev.action.type}</span>
          </div>
          <div className="od-event-body">{ev.thought}</div>
          <div className="od-event-code">{ev.action_summary}</div>
        </>
      );
    case 'approval_needed':
      return (
        <>
          <div className="od-event-head">
            <span>Aguardando sua confirmação</span>
            <span className="od-badge od-badge-danger">
              Risco {ev.request.riskLevel === 'high' ? 'Alto' : ev.request.riskLevel === 'medium' ? 'Médio' : 'Baixo'}
            </span>
          </div>
          <div className="od-event-body">{ev.request.reason}</div>
        </>
      );
    case 'executed':
      return (
        <>
          <div className="od-event-head">
            <span>Passo {ev.step} · Ação executada</span>
            <span className="od-badge od-badge-emerald">OK</span>
          </div>
          <div className="od-event-body">{ev.action_summary}</div>
          <div className="od-event-code">{ev.output}</div>
        </>
      );
    case 'overlay_updated':
      return (
        <>
          <div className="od-event-head">
            <span>Overlay visual atualizado</span>
            <span className="od-badge od-badge-emerald">
              {ev.annotations.length} marcações
            </span>
          </div>
          {ev.message && <div className="od-event-body">{ev.message}</div>}
        </>
      );
    case 'blocked':
      return (
        <div role="alert">
          <div className="od-event-head">
            <span>Bloqueado pela camada de segurança</span>
            <span className="od-badge od-badge-danger">Bloqueado</span>
          </div>
          <div className="od-event-body">{ev.reason}</div>
        </div>
      );
    case 'stopped':
      return (
        <>
          <div className="od-event-head">
            <span>Execução interrompida</span>
            <span className="od-badge od-badge-amber">Parado</span>
          </div>
          <div className="od-event-body">{ev.reason}</div>
        </>
      );
    case 'completed':
      return (
        <>
          <div className="od-event-head">
            <span>Tarefa concluída ({ev.steps} passo{ev.steps === 1 ? '' : 's'})</span>
            <span className="od-badge od-badge-emerald">Finalizado</span>
          </div>
          <div className="od-event-body">{ev.summary}</div>
        </>
      );
    case 'error':
      return (
        <div role="alert">
          <div className="od-event-head">
            <span>Erro no provedor</span>
            <span className="od-badge od-badge-danger">Erro</span>
          </div>
          <div className="od-event-body">{ev.message}</div>
        </div>
      );
  }
}
