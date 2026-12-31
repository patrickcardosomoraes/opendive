import { useCallback, useEffect, useRef, useState } from 'react';
import { ApprovalDialog } from './components/ApprovalDialog';
import { CommandBar } from './components/CommandBar';
import { IconCpu, IconMac, IconRadar, IconShield, IconTerminal } from './components/Icons';
import { PermissionCheck } from './components/PermissionCheck';
import { ProviderHub } from './components/ProviderHub';
import { SafetyGuard } from './components/SafetyGuard';
import { SessionTimeline } from './components/SessionTimeline';
import {
  captureScreenPreview,
  checkPermissions,
  clearAuditLog,
  clearOverlay,
  detectCliBridges,
  getAuditLog,
  getConfig,
  openPermissionSettings,
  resolveApproval,
  saveApiKey,
  saveConfig,
  startAgentTask,
  stopAgent,
  subscribeFocusCommandBar,
  subscribeSessionEvents,
} from './lib/tauriBridge';
import type {
  AgentMode,
  AppConfig,
  ApprovalRequest,
  AuditEntry,
  CliBridgeStatus,
  NavSection,
  OverlayAnnotation,
  PermissionStatus,
  ScreenContext,
  SessionEvent,
  ThemePreference,
} from './types/opendive';

const SECTION_TITLES: Record<NavSection, string> = {
  command: 'Central de Comando',
  providers: 'Provedores & Assinaturas',
  safety: 'Privacidade & Segurança',
  permissions: 'macOS & Permissões',
};

export function App() {
  const [section, setSection] = useState<NavSection>('command');
  const [theme, setTheme] = useState<ThemePreference>('system');
  const [config, setConfig] = useState<AppConfig | null>(null);
  const [permissions, setPermissions] = useState<PermissionStatus | null>(null);
  const [cliStatuses, setCliStatuses] = useState<CliBridgeStatus[]>([]);
  const [screenContext, setScreenContext] = useState<ScreenContext | null>(null);
  const [auditLog, setAuditLog] = useState<AuditEntry[]>([]);
  const [events, setEvents] = useState<SessionEvent[]>([]);
  const [isRunning, setIsRunning] = useState(false);
  const [pendingApproval, setPendingApproval] = useState<ApprovalRequest | null>(null);
  const [overlayAnnotations, setOverlayAnnotations] = useState<OverlayAnnotation[]>([]);
  const [overlayMessage, setOverlayMessage] = useState<string | null>(null);
  const [focusSignal, setFocusSignal] = useState(0);
  const [errorBanner, setErrorBanner] = useState<string | null>(null);

  const lastEscTimeRef = useRef<number>(0);
  const mainRef = useRef<HTMLElement>(null);

  // Sync theme attribute on <html>
  useEffect(() => {
    if (theme === 'system') {
      delete document.documentElement.dataset.theme;
    } else {
      document.documentElement.dataset.theme = theme;
    }
  }, [theme]);

  // Keep page title synchronized with active view and reset scroll position
  useEffect(() => {
    document.title = `${SECTION_TITLES[section]} | OpenDive`;
    if (mainRef.current) {
      mainRef.current.scrollTop = 0;
    }
  }, [section]);

  const refreshAudit = useCallback(async () => {
    const items = await getAuditLog(50);
    setAuditLog(items);
  }, []);

  const refreshScreen = useCallback(async () => {
    try {
      const ctx = await captureScreenPreview();
      setScreenContext(ctx);
    } catch {
      // Non-fatal in preview
    }
  }, []);

  const refreshClis = useCallback(async () => {
    const list = await detectCliBridges();
    setCliStatuses(list);
  }, []);

  const refreshPermissions = useCallback(async () => {
    const perms = await checkPermissions();
    setPermissions(perms);
  }, []);

  // Initial boot load
  useEffect(() => {
    let active = true;
    (async () => {
      try {
        const [cfg, perms, clis, screen, audit] = await Promise.all([
          getConfig(),
          checkPermissions(),
          detectCliBridges(),
          captureScreenPreview(),
          getAuditLog(50),
        ]);
        if (!active) return;
        setConfig(cfg);
        setPermissions(perms);
        setCliStatuses(clis);
        setScreenContext(screen);
        setAuditLog(audit);
      } catch (err) {
        if (active) {
          setErrorBanner(
            err instanceof Error ? err.message : 'Falha ao inicializar OpenDive.'
          );
        }
      }
    })();

    return () => {
      active = false;
    };
  }, []);

  // Subscribe to backend session events and global shortcut focus (StrictMode-safe)
  useEffect(() => {
    let cancelled = false;
    let unlistenEvents: (() => void) | undefined;
    let unlistenFocus: (() => void) | undefined;

    subscribeSessionEvents((ev) => {
      if (cancelled) return;
      setEvents((prev) => [...prev, ev]);

      if (ev.kind === 'started') {
        setIsRunning(true);
        setErrorBanner(null);
      } else if (ev.kind === 'approval_needed') {
        setPendingApproval(ev.request);
      } else if (ev.kind === 'overlay_updated') {
        setOverlayAnnotations(ev.annotations);
        setOverlayMessage(ev.message ?? null);
      } else if (
        ev.kind === 'completed' ||
        ev.kind === 'stopped' ||
        ev.kind === 'blocked' ||
        ev.kind === 'error'
      ) {
        setIsRunning(false);
        setPendingApproval(null);
        void refreshAudit();
      }
    }).then((fn) => {
      if (cancelled) {
        fn();
      } else {
        unlistenEvents = fn;
      }
    });

    subscribeFocusCommandBar(() => {
      if (cancelled) return;
      setSection('command');
      setFocusSignal((n) => n + 1);
    }).then((fn) => {
      if (cancelled) {
        fn();
      } else {
        unlistenFocus = fn;
      }
    });

    return () => {
      cancelled = true;
      unlistenEvents?.();
      unlistenFocus?.();
    };
  }, [refreshAudit]);

  // Hardware-priority double-Esc kill switch inside window
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape' && isRunning) {
        const now = Date.now();
        if (now - lastEscTimeRef.current <= 600) {
          lastEscTimeRef.current = 0;
          void stopAgent();
        } else {
          lastEscTimeRef.current = now;
        }
      }
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, [isRunning]);

  const handleSaveConfig = async (next: AppConfig) => {
    const saved = await saveConfig(next);
    setConfig(saved);
  };

  const handleSaveApiKey = async (providerId: string, apiKey: string) => {
    const updated = await saveApiKey(providerId, apiKey);
    setConfig(updated);
  };

  const handleModeChange = async (mode: AgentMode) => {
    if (!config) return;
    await handleSaveConfig({ ...config, mode });
  };

  const handleSubmitGoal = async (goal: string) => {
    setErrorBanner(null);
    try {
      await startAgentTask(goal);
    } catch (err) {
      setErrorBanner(err instanceof Error ? err.message : String(err));
      setIsRunning(false);
    }
  };

  const handleStop = async () => {
    await stopAgent();
    setIsRunning(false);
    setPendingApproval(null);
  };

  const handleApprovalDecision = async (requestId: string, approved: boolean) => {
    setPendingApproval(null);
    await resolveApproval(requestId, approved);
  };

  const handleClearOverlay = async () => {
    await clearOverlay();
    setOverlayAnnotations([]);
    setOverlayMessage(null);
  };

  const activeProvider = config?.providers.find((p) => p.id === config.activeProviderId);

  return (
    <div className="od-shell">
      <aside className="od-sidebar">
        <div className="od-brand">
          <div className="od-brand-mark">
            <IconRadar />
          </div>
          <div>
            <div className="od-brand-title">OpenDive</div>
            <div className="od-brand-sub">macOS · Multi-LLM</div>
          </div>
        </div>

        <nav aria-label="Navegação principal">
          <ul className="od-nav-list">
            <li>
              <button
                type="button"
                className="od-nav-btn"
                aria-current={section === 'command' ? 'page' : undefined}
                onClick={() => setSection('command')}
              >
                <IconTerminal />
                <span>Comando</span>
              </button>
            </li>
            <li>
              <button
                type="button"
                className="od-nav-btn"
                aria-current={section === 'providers' ? 'page' : undefined}
                onClick={() => setSection('providers')}
              >
                <IconCpu />
                <span>Provedores</span>
              </button>
            </li>
            <li>
              <button
                type="button"
                className="od-nav-btn"
                aria-current={section === 'safety' ? 'page' : undefined}
                onClick={() => setSection('safety')}
              >
                <IconShield />
                <span>Segurança</span>
              </button>
            </li>
            <li>
              <button
                type="button"
                className="od-nav-btn"
                aria-current={section === 'permissions' ? 'page' : undefined}
                onClick={() => setSection('permissions')}
              >
                <IconMac />
                <span>macOS</span>
              </button>
            </li>
          </ul>
        </nav>

        <div className="od-sidebar-footer">
          <div className="od-shortcut-hint">
            <span>Ativar</span>
            <span>
              <kbd>⌘</kbd> <kbd>⇧</kbd> <kbd>Space</kbd>
            </span>
          </div>
          <div className="od-shortcut-hint">
            <span>Parar tudo</span>
            <span>
              <kbd>Esc</kbd> × 2
            </span>
          </div>
        </div>
      </aside>

      <div className="od-workspace">
        <header className="od-topbar">
          <h1 className="od-page-title">{SECTION_TITLES[section]}</h1>

          <div className="od-topbar-actions">
            {activeProvider && (
              <button
                type="button"
                className="od-btn od-btn-sm"
                onClick={() => setSection('providers')}
              >
                <span
                  aria-hidden="true"
                  style={{
                    width: 7,
                    height: 7,
                    borderRadius: '50%',
                    background: 'var(--accent-emerald)',
                  }}
                />
                <span>{activeProvider.name}</span>
              </button>
            )}

            <label htmlFor="theme-select" className="visually-hidden">
              Tema da interface
            </label>
            <select
              id="theme-select"
              className="od-select"
              style={{ minBlockSize: 30, fontSize: 12 }}
              value={theme}
              onChange={(e) => setTheme(e.target.value as ThemePreference)}
            >
              <option value="system">Tema: Sistema</option>
              <option value="light">Tema: Claro</option>
              <option value="dark">Tema: Escuro</option>
            </select>
          </div>
        </header>

        <main ref={mainRef} className="od-main" id="main-content">
          {errorBanner && (
            <div
              role="alert"
              className="od-panel"
              style={{
                borderColor: 'var(--accent-danger)',
                background: 'var(--accent-danger-soft)',
                padding: '12px 16px',
              }}
            >
              <strong>Erro:</strong> {errorBanner}
            </div>
          )}

          {!config ? (
            <div className="od-panel">Carregando configuração do OpenDive...</div>
          ) : (
            <>
              {section === 'command' && (
                <>
                  <CommandBar
                    mode={config.mode}
                    voiceLanguage={config.voiceLanguage}
                    isRunning={isRunning}
                    onModeChange={handleModeChange}
                    onSubmitGoal={handleSubmitGoal}
                    onStop={handleStop}
                    focusSignal={focusSignal}
                  />
                  <SessionTimeline
                    events={events}
                    screenContext={screenContext}
                    overlayAnnotations={overlayAnnotations}
                    overlayMessage={overlayMessage}
                    onRefreshScreen={refreshScreen}
                    onClearOverlay={handleClearOverlay}
                    onClearEvents={() => setEvents([])}
                  />
                </>
              )}

              {section === 'providers' && (
                <ProviderHub
                  config={config}
                  cliStatuses={cliStatuses}
                  onRefreshClis={refreshClis}
                  onSaveConfig={handleSaveConfig}
                  onSaveApiKey={handleSaveApiKey}
                />
              )}

              {section === 'safety' && (
                <SafetyGuard
                  config={config}
                  auditLog={auditLog}
                  onSaveConfig={handleSaveConfig}
                  onClearAudit={async () => {
                    await clearAuditLog();
                    await refreshAudit();
                  }}
                  onRefreshAudit={refreshAudit}
                />
              )}

              {section === 'permissions' && (
                <PermissionCheck
                  permissions={permissions}
                  onRefresh={refreshPermissions}
                  onOpenPane={(pane) => {
                    void openPermissionSettings(pane);
                  }}
                />
              )}
            </>
          )}
        </main>
      </div>

      <ApprovalDialog
        request={pendingApproval}
        onDecision={handleApprovalDecision}
      />
    </div>
  );
}

export default App;
