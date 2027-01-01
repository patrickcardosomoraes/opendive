import { useState } from 'react';
import type { AuditEntry } from '../../types/opendive';

interface HistorySettingsProps {
  entries: AuditEntry[];
  onClear: () => Promise<void>;
}

const OUTCOMES: Record<string, { label: string; tone: 'ok' | 'stop' }> = {
  completed: { label: 'Concluído', tone: 'ok' },
  executed: { label: 'Feito', tone: 'ok' },
  jev_skipped: { label: 'IA principal', tone: 'ok' },
  page_read: { label: 'Lida', tone: 'ok' },
  overlay_drawn: { label: 'Mostrado', tone: 'ok' },
  awaiting_user_input: { label: 'Perguntou', tone: 'ok' },
  blocked_privacy: { label: 'Não olhou', tone: 'stop' },
  blocked_safety: { label: 'Bloqueado', tone: 'stop' },
  rejected_by_user: { label: 'Você recusou', tone: 'stop' },
  stopped_by_user: { label: 'Você parou', tone: 'stop' },
  provider_error: { label: 'Erro da IA', tone: 'stop' },
  action_error: { label: 'Falhou', tone: 'stop' },
};

/** Quanto a ação levou, da leitura da tela ao fim. */
function seconds({ timing }: AuditEntry): string {
  if (!timing) return '';
  const total = (timing.lookMs + timing.thinkMs + timing.actMs) / 1000;
  return ` · ${total.toLocaleString('pt-BR', { minimumFractionDigits: 1, maximumFractionDigits: 1 })} s`;
}

function dayLabel(date: Date): string {
  const today = new Date();
  const yesterday = new Date(today);
  yesterday.setDate(today.getDate() - 1);
  if (date.toDateString() === today.toDateString()) return 'Hoje';
  if (date.toDateString() === yesterday.toDateString()) return 'Ontem';
  return date.toLocaleDateString('pt-BR', { day: 'numeric', month: 'long' });
}

export function HistorySettings({ entries, onClear }: HistorySettingsProps) {
  const [confirming, setConfirming] = useState(false);
  const days = new Map<string, AuditEntry[]>();
  for (const entry of entries) {
    const label = dayLabel(new Date(entry.timestamp));
    days.set(label, [...(days.get(label) ?? []), entry]);
  }

  return (
    <>
      <p className="lead">
        O que o OpenDive fez neste Mac. Fica só aqui, e nenhuma imagem da tela é guardada.
      </p>
      {entries.length === 0 && <p className="empty">Nada por enquanto. A primeira tarefa aparece aqui.</p>}
      {[...days].map(([day, items]) => (
        <section key={day} className="group">
          <h3>{day}</h3>
          <ol className="history">
            {items.map((entry) => {
              const outcome = OUTCOMES[entry.outcome] ?? { label: entry.outcome, tone: 'ok' };
              return (
                <li key={entry.id}>
                  <time dateTime={entry.timestamp}>
                    {new Date(entry.timestamp).toLocaleTimeString('pt-BR', {
                      hour: '2-digit',
                      minute: '2-digit',
                    })}
                  </time>
                  <span>
                    {entry.summary}
                    <small>
                      {entry.activeApp}
                      {seconds(entry)}
                      {entry.providerId === 'Jev' && entry.outcome !== 'jev_skipped' && ' · escolhido pelo Jev'}
                      {entry.requestedBy && ` · pedido do ${entry.requestedBy}`}
                    </small>
                  </span>
                  <span className="state" data-ready={outcome.tone === 'ok'}>
                    {outcome.label}
                  </span>
                </li>
              );
            })}
          </ol>
        </section>
      ))}
      {entries.length > 0 && (
        <div className="history-clear">
          {confirming ? (
            <>
              <span>Apagar todo o histórico deste Mac?</span>
              <button type="button" className="btn btn-small" onClick={() => setConfirming(false)}>
                Manter
              </button>
              <button
                type="button"
                className="btn btn-small btn-stop"
                onClick={() => {
                  setConfirming(false);
                  void onClear();
                }}
              >
                Apagar
              </button>
            </>
          ) : (
            <button type="button" className="link" onClick={() => setConfirming(true)}>
              Apagar histórico
            </button>
          )}
        </div>
      )}
    </>
  );
}
