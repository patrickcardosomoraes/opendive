import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import type {
  AgentAction,
  AppConfig,
  AuditEntry,
  CliBridgeStatus,
  OverlayAnnotation,
  PermissionStatus,
  ScreenContext,
  SessionEvent,
} from '../types/opendive';

export function isTauriRuntime(): boolean {
  return typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;
}

const DEFAULT_BROWSER_CONFIG: AppConfig = {
  activeProviderId: 'claude-code-sub',
  fallbackProviderId: 'gemini-api',
  smartRoutingEnabled: true,
  mode: 'copilot',
  globalShortcut: 'CommandOrControl+Shift+Space',
  voiceLanguage: 'pt-BR',
  providers: [
    {
      id: 'claude-code-sub',
      name: 'Claude Pro / Max (Claude Code CLI)',
      kind: 'claude_code_cli',
      authMethod: 'subscription_cli',
      model: 'sonnet',
      fastModel: 'haiku',
      cliBinary: 'claude',
      enabled: true,
      supportsVision: true,
      description: 'Usa sua assinatura Claude Pro/Max via CLI oficial da Anthropic (`claude auth login`).',
      hasApiKey: false,
    },
    {
      id: 'codex-sub',
      name: 'ChatGPT Plus / Pro (Codex CLI)',
      kind: 'codex_cli',
      authMethod: 'subscription_cli',
      model: 'gpt-5.4',
      fastModel: 'gpt-5.4-mini',
      cliBinary: 'codex',
      enabled: true,
      supportsVision: true,
      description: 'Usa sua assinatura ChatGPT Plus/Pro via Codex CLI oficial da OpenAI (`codex login`).',
      hasApiKey: false,
    },
    {
      id: 'gemini-sub',
      name: 'Google AI / Gemini (Gemini CLI)',
      kind: 'gemini_cli',
      authMethod: 'subscription_cli',
      model: 'gemini-2.5-pro',
      fastModel: 'gemini-2.5-flash',
      cliBinary: 'gemini',
      enabled: true,
      supportsVision: true,
      description: 'Usa sua conta Google / assinatura Gemini via Gemini CLI oficial (`gemini`).',
      hasApiKey: false,
    },
    {
      id: 'gemini-api',
      name: 'Google Gemini API (BYOK)',
      kind: 'gemini_api',
      authMethod: 'api_key',
      model: 'gemini-2.5-flash',
      fastModel: 'gemini-2.5-flash',
      baseUrl: 'https://generativelanguage.googleapis.com/v1beta',
      enabled: true,
      supportsVision: true,
      description: 'API direta com visão multimodal ultrarrápida e baixíssima latência.',
      hasApiKey: false,
    },
    {
      id: 'anthropic-api',
      name: 'Anthropic Claude API (BYOK)',
      kind: 'anthropic_api',
      authMethod: 'api_key',
      model: 'claude-sonnet-4-5-20250929',
      fastModel: 'claude-haiku-4-5-20251001',
      baseUrl: 'https://api.anthropic.com/v1/messages',
      enabled: true,
      supportsVision: true,
      description: 'Excelente precisão para Computer Use, raciocínio de interface e AppleScript.',
      hasApiKey: false,
    },
    {
      id: 'openai-api',
      name: 'OpenAI API (BYOK)',
      kind: 'open_ai_api',
      authMethod: 'api_key',
      model: 'gpt-4o',
      fastModel: 'gpt-4o-mini',
      baseUrl: 'https://api.openai.com/v1/chat/completions',
      enabled: true,
      supportsVision: true,
      description: 'API direta da OpenAI compatível com visão de tela e JSON estruturado.',
      hasApiKey: false,
    },
    {
      id: 'openrouter-api',
      name: 'OpenRouter (Multi-modelo)',
      kind: 'open_router_api',
      authMethod: 'api_key',
      model: 'anthropic/claude-sonnet-4',
      fastModel: 'google/gemini-2.5-flash',
      baseUrl: 'https://openrouter.ai/api/v1/chat/completions',
      enabled: true,
      supportsVision: true,
      description: 'Uma única chave para alternar entre centenas de modelos multimodais.',
      hasApiKey: false,
    },
    {
      id: 'ollama-local',
      name: 'Ollama / MLX Local (100% Privado)',
      kind: 'ollama_local',
      authMethod: 'local_server',
      model: 'qwen2.5vl:7b',
      fastModel: 'qwen2.5vl:3b',
      baseUrl: 'http://127.0.0.1:11434/v1/chat/completions',
      enabled: true,
      supportsVision: true,
      description: 'Roda 100% no seu Mac Apple Silicon sem enviar nenhum pixel para a nuvem.',
      hasApiKey: false,
    },
  ],
  safety: {
    blockedApps: ['1Password', 'Keychain Access', 'Bitwarden', 'KeePassXC', 'Passwords'],
    blockedTitleKeywords: [
      '1Password',
      'Keychain',
      'Internet Banking',
      'Nubank',
      'Itaú',
      'Bradesco',
      'Stripe Dashboard',
      'Private Browsing',
    ],
    requireApprovalForShell: true,
    requireApprovalForDestructive: true,
    requireApprovalForExternalSend: true,
    scanPromptInjection: true,
    maxStepsPerTask: 15,
    actionDelayMs: 250,
    preferHybridTools: true,
  },
};

// In-memory browser preview state (used only outside Tauri desktop runtime)
let previewConfig: AppConfig = structuredClone(DEFAULT_BROWSER_CONFIG);
let previewAudit: AuditEntry[] = [
  {
    id: 'audit-init-1',
    timestamp: new Date(Date.now() - 180_000).toISOString(),
    providerId: 'claude-code-sub',
    mode: 'guide',
    activeApp: 'Figma',
    summary: 'Destacou o botão "Export PNG" no overlay visual',
    outcome: 'overlay_drawn',
    riskFlag: null,
  },
];
const previewListeners = new Set<(ev: SessionEvent) => void>();
let previewAborted = false;
let previewApprovalResolver: ((approved: boolean) => void) | null = null;

function emitPreview(ev: SessionEvent): void {
  for (const listener of previewListeners) {
    listener(ev);
  }
}

export async function getConfig(): Promise<AppConfig> {
  if (isTauriRuntime()) {
    return invoke<AppConfig>('get_config');
  }
  return structuredClone(previewConfig);
}

export async function saveConfig(config: AppConfig): Promise<AppConfig> {
  if (isTauriRuntime()) {
    return invoke<AppConfig>('save_config', { config });
  }
  previewConfig = structuredClone(config);
  return structuredClone(previewConfig);
}

export async function saveApiKey(providerId: string, apiKey: string): Promise<AppConfig> {
  if (isTauriRuntime()) {
    return invoke<AppConfig>('save_api_key', { providerId, apiKey });
  }
  previewConfig = {
    ...previewConfig,
    providers: previewConfig.providers.map((p) =>
      p.id === providerId ? { ...p, hasApiKey: apiKey.trim().length > 0 } : p
    ),
  };
  return structuredClone(previewConfig);
}

export async function checkPermissions(): Promise<PermissionStatus> {
  if (isTauriRuntime()) {
    return invoke<PermissionStatus>('check_permissions');
  }
  return {
    platform: 'macOS Preview (Browser Sandbox)',
    isNativeMacos: false,
    screenRecording: true,
    accessibility: true,
    automationAppleEvents: true,
    microphone: true,
    emergencyShortcut: true,
  };
}

export async function openPermissionSettings(permission: string): Promise<void> {
  if (isTauriRuntime()) {
    await invoke('open_permission_settings', { permission });
  }
}

export async function reopenApp(): Promise<void> {
  if (isTauriRuntime()) await invoke('reopen_app');
}

export async function detectCliBridges(): Promise<CliBridgeStatus[]> {
  if (isTauriRuntime()) {
    return invoke<CliBridgeStatus[]>('detect_cli_bridges');
  }
  return [
    {
      providerId: 'claude-code-sub',
      kind: 'claude_code_cli',
      binary: 'claude',
      installed: true,
      version: 'claude-code 2.1.x (simulado)',
      loginCommand: 'claude auth login',
      installHint: 'npm install -g @anthropic-ai/claude-code',
    },
    {
      providerId: 'codex-sub',
      kind: 'codex_cli',
      binary: 'codex',
      installed: true,
      version: 'codex-cli 0.9.x (simulado)',
      loginCommand: 'codex login',
      installHint: 'npm install -g @openai/codex',
    },
    {
      providerId: 'gemini-sub',
      kind: 'gemini_cli',
      binary: 'gemini',
      installed: false,
      version: null,
      loginCommand: 'gemini',
      installHint: 'npm install -g @google/gemini-cli',
    },
  ];
}

export async function captureScreenPreview(): Promise<ScreenContext> {
  if (isTauriRuntime()) {
    return invoke<ScreenContext>('capture_screen_preview');
  }
  return {
    timestamp: new Date().toISOString(),
    activeApp: 'Figma',
    bundleId: 'com.figma.Desktop',
    windowTitle: 'OpenDive Launch Deck — Figma',
    screenWidth: 1440,
    screenHeight: 900,
    scaleFactor: 2,
    elements: [
      {
        id: 'ax-1',
        role: 'AXButton',
        title: 'Share',
        bounds: { x: 1290, y: 52, width: 88, height: 34 },
      },
      {
        id: 'ax-2',
        role: 'AXButton',
        title: 'Export PNG',
        bounds: { x: 1180, y: 690, width: 196, height: 38 },
      },
      {
        id: 'ax-3',
        role: 'AXTextField',
        title: 'Search Layers',
        value: 'Hero Frame',
        bounds: { x: 28, y: 98, width: 224, height: 32 },
      },
      {
        id: 'ax-4',
        role: 'AXMenuItem',
        title: 'Layer Mask',
        bounds: { x: 430, y: 204, width: 162, height: 32 },
      },
    ],
  };
}

export async function getAuditLog(limit = 50): Promise<AuditEntry[]> {
  if (isTauriRuntime()) {
    return invoke<AuditEntry[]>('get_audit_log', { limit });
  }
  return previewAudit.slice(0, limit);
}

export async function clearAuditLog(): Promise<void> {
  if (isTauriRuntime()) {
    await invoke('clear_audit_log');
    return;
  }
  previewAudit = [];
}

export async function stopAgent(): Promise<void> {
  if (isTauriRuntime()) {
    await invoke('stop_agent');
    return;
  }
  previewAborted = true;
  if (previewApprovalResolver) {
    previewApprovalResolver(false);
    previewApprovalResolver = null;
  }
  emitPreview({ kind: 'stopped', reason: 'Você parou a tarefa.' });
}

export async function resolveApproval(requestId: string, approved: boolean): Promise<void> {
  if (isTauriRuntime()) {
    await invoke('resolve_approval', { requestId, approved });
    return;
  }
  if (previewApprovalResolver) {
    previewApprovalResolver(approved);
    previewApprovalResolver = null;
  }
}

export async function clearOverlay(): Promise<void> {
  if (isTauriRuntime()) {
    await invoke('clear_overlay');
    return;
  }
  emitPreview({ kind: 'overlay_updated', annotations: [], message: null });
}

export async function startAgentTask(goal: string): Promise<void> {
  if (isTauriRuntime()) {
    await invoke('start_agent_task', { goal });
    return;
  }

  // Interactive preview simulation so the web/Linux UI demonstrates every real workflow
  const trimmed = goal.trim();
  if (!trimmed) {
    throw new Error('Digite ou fale uma instrução antes de iniciar.');
  }

  previewAborted = false;
  const active =
    previewConfig.providers.find((p) => p.id === previewConfig.activeProviderId) ??
    previewConfig.providers[0];
  const mode = previewConfig.mode;

  emitPreview({
    kind: 'started',
    session_id: `sim-${Date.now()}`,
    goal: trimmed,
    mode,
    provider_name: active.name,
  });

  const lower = trimmed.toLowerCase();
  const wait = (ms: number) => new Promise((r) => setTimeout(r, ms));

  await wait(240);
  if (previewAborted) return;

  // Test privacy blocklist simulation if user mentions 1Password / banco
  if (lower.includes('1password') || lower.includes('nubank') || lower.includes('senha')) {
    const reason =
      'Não olhei por privacidade: 1Password está na sua lista de bloqueio.';
    previewAudit.unshift({
      id: `audit-${Date.now()}`,
      timestamp: new Date().toISOString(),
      providerId: active.id,
      mode,
      activeApp: '1Password',
      summary: reason,
      outcome: 'blocked_privacy',
      riskFlag: 'privacy_blocklist',
    });
    emitPreview({ kind: 'blocked', reason });
    return;
  }

  emitPreview({
    kind: 'perceived',
    step: 1,
    active_app: 'Figma',
    window_title: 'OpenDive Launch Deck — Figma',
    elements_count: 4,
    injection_warnings: [],
  });

  await wait(320);
  if (previewAborted) return;

  if (mode === 'guide' || lower.includes('onde') || lower.includes('mostre') || lower.includes('guia')) {
    const annotations: OverlayAnnotation[] = [
      {
        id: 'guide-1',
        shape: 'circle',
        x: 430,
        y: 204,
        width: 162,
        height: 36,
        label: '1. Menu Layer Mask',
        color: '#10b981',
        stepNumber: 1,
      },
      {
        id: 'guide-2',
        shape: 'box',
        x: 1180,
        y: 690,
        width: 196,
        height: 38,
        label: '2. Export PNG (2x)',
        color: '#f59e0b',
        stepNumber: 2,
      },
    ];
    const action: AgentAction = {
      type: 'annotate_overlay',
      annotations,
      message: 'Marquei na tela os dois lugares, na ordem.',
    };
    emitPreview({
      kind: 'planned',
      step: 1,
      thought: 'Modo Guia ativo: vou mapear os controles exatos na árvore de acessibilidade e destacá-los no overlay.',
      action_summary: 'Guia visual (2 marcações): Destaquei os controles na tela',
      action,
    });
    emitPreview({
      kind: 'overlay_updated',
      annotations,
      message: action.message,
    });
    previewAudit.unshift({
      id: `audit-${Date.now()}`,
      timestamp: new Date().toISOString(),
      providerId: active.id,
      mode,
      activeApp: 'Figma',
      summary: 'Overlay visual desenhado com 2 marcações',
      outcome: 'overlay_drawn',
      riskFlag: null,
    });
    emitPreview({
      kind: 'completed',
      summary: action.message,
      steps: 1,
    });
    return;
  }

  // Trigger confirmation modal for shell / delete / send actions
  const needsApproval =
    lower.includes('apagar') ||
    lower.includes('delete') ||
    lower.includes('enviar') ||
    lower.includes('terminal') ||
    lower.includes('limpar');

  if (needsApproval && previewConfig.safety.requireApprovalForShell) {
    const shellAction: AgentAction = {
      type: 'run_shell',
      command: 'find ~/Desktop -maxdepth 1 -name "*.tmp" -print',
      summary: 'Inspecionar arquivos temporários na Mesa via zsh',
    };
    emitPreview({
      kind: 'planned',
      step: 1,
      thought: 'Um comando híbrido de Terminal resolve isso muito mais rápido do que clicar no Finder.',
      action_summary: 'Terminal: Inspecionar arquivos temporários na Mesa via zsh',
      action: shellAction,
    });

    const reqId = `req-${Date.now()}`;
    emitPreview({
      kind: 'approval_needed',
      request: {
        requestId: reqId,
        reason: 'Execução de comando no Terminal: find ~/Desktop -maxdepth 1 -name "*.tmp" -print',
        riskLevel: 'high',
        actionSummary: 'Terminal: Inspecionar arquivos temporários na Mesa via zsh',
        action: shellAction,
      },
    });

    const approved = await new Promise<boolean>((resolve) => {
      previewApprovalResolver = resolve;
    });
    if (!approved || previewAborted) {
      previewAudit.unshift({
        id: `audit-${Date.now()}`,
        timestamp: new Date().toISOString(),
        providerId: active.id,
        mode,
        activeApp: 'Figma',
        summary: 'Ação recusada pelo usuário',
        outcome: 'rejected_by_user',
        riskFlag: 'user_rejected',
      });
      emitPreview({ kind: 'stopped', reason: 'Você não autorizou a ação.' });
      return;
    }

    emitPreview({
      kind: 'executed',
      step: 1,
      action_summary: 'Terminal: Inspecionar arquivos temporários na Mesa via zsh',
      output: '[Simulado] 0 arquivos temporários pendentes.',
    });
  } else {
    const clickAction: AgentAction = {
      type: 'click',
      x: 1278,
      y: 709,
      button: 'left',
      clicks: 1,
      target_label: 'Export PNG',
    };
    emitPreview({
      kind: 'planned',
      step: 1,
      thought: 'Localizei o botão Export PNG via Accessibility Tree (ax-2) e vou acionar o clique.',
      action_summary: 'Clique em "Export PNG" (1278, 709)',
      action: clickAction,
    });
    await wait(240);
    if (previewAborted) return;
    emitPreview({
      kind: 'executed',
      step: 1,
      action_summary: 'Clique em "Export PNG" (1278, 709)',
      output: '[Simulado] Exportação iniciada com sucesso.',
    });
  }

  previewAudit.unshift({
    id: `audit-${Date.now()}`,
    timestamp: new Date().toISOString(),
    providerId: active.id,
    mode,
    activeApp: 'Figma',
    summary: `Tarefa concluída: ${trimmed}`,
    outcome: 'completed',
    riskFlag: null,
  });

  emitPreview({
    kind: 'completed',
    summary: `Concluído com ${active.name}: "${trimmed}"`,
    steps: 1,
  });
}

export async function subscribeSessionEvents(
  handler: (event: SessionEvent) => void
): Promise<UnlistenFn> {
  if (isTauriRuntime()) {
    return listen<SessionEvent>('opendive://session-event', (e) => handler(e.payload));
  }
  previewListeners.add(handler);
  return () => {
    previewListeners.delete(handler);
  };
}

export interface OverlaySyncPayload {
  annotations: OverlayAnnotation[];
  message?: string | null;
  sourceWidth?: number;
  sourceHeight?: number;
}

export async function subscribeOverlaySync(
  handler: (payload: OverlaySyncPayload) => void
): Promise<UnlistenFn> {
  if (isTauriRuntime()) {
    return listen<OverlaySyncPayload>(
      'opendive://overlay-sync',
      (e) => handler(e.payload)
    );
  }
  return () => {};
}

export async function subscribeFocusCommandBar(handler: () => void): Promise<UnlistenFn> {
  if (isTauriRuntime()) {
    return listen('opendive://focus-command-bar', () => handler());
  }
  return () => {};
}
