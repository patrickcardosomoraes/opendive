import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import type {
  AgentAction,
  AgentsView,
  AppConfig,
  AuditEntry,
  CliBridgeStatus,
  Knock,
  OverlayAnnotation,
  PermissionStatus,
  ScreenContext,
  SessionEvent,
  ModelList,
  ThemePreference,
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
  jev: { enabled: false, hasApiKey: false },
  behind: true,
  pointer: true,
  providers: [
    {
      id: 'claude-code-sub',
      name: 'Claude Pro / Max (Claude Code CLI)',
      kind: 'claude_code_cli',
      authMethod: 'subscription_cli',
      model: 'opus',
      fastModel: 'sonnet',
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
      model: 'gpt-6.2-sol',
      fastModel: null,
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
      fastModel: 'gemini-3-flash-preview',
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
      model: 'gemini-helium',
      fastModel: null,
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
      model: 'claude-opus-5-6',
      fastModel: 'claude-sonnet-5-6',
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
      model: 'gpt-6.2-sol',
      fastModel: null,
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
      model: 'anthropic/claude-sonnet-5.6',
      fastModel: null,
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
  const hasApiKey = apiKey.trim().length > 0;
  previewConfig = {
    ...previewConfig,
    jev: providerId === 'jev' ? { enabled: previewConfig.jev.enabled && hasApiKey, hasApiKey } : previewConfig.jev,
    providers: previewConfig.providers.map((p) =>
      p.id === providerId ? { ...p, hasApiKey: apiKey.trim().length > 0 } : p
    ),
  };
  return structuredClone(previewConfig);
}

/** Pergunta à TypeSafe se a chave salva vale. Só a chave é enviada. */
export async function checkJevKey(): Promise<void> {
  if (isTauriRuntime()) await invoke('check_jev_key');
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

/** Leva a barra com o mouse até a pessoa soltar. Falso quando foi só um toque. */
export async function dragBar(): Promise<[number, number] | null> {
  return isTauriRuntime() ? invoke<[number, number] | null>('drag_bar') : null;
}

/** Um pedaço desenhado da janela, contado do canto dela. O primeiro é a barra. */
export interface Block {
  x: number;
  y: number;
  width: number;
  height: number;
  radius: number;
}

/** Diz se há vidro do sistema atrás do desenho. */
export async function drawBlocks(blocks: Block[] | null): Promise<boolean> {
  return isTauriRuntime() ? invoke<boolean>('draw_blocks', { blocks }) : false;
}

export async function setLook(look: ThemePreference): Promise<void> {
  if (isTauriRuntime()) await invoke('set_look', { look });
}

export async function installApp(): Promise<void> {
  if (isTauriRuntime()) await invoke('install_app');
}

export async function listModels(providerId: string): Promise<ModelList> {
  if (isTauriRuntime()) {
    return invoke<ModelList>('list_models', { providerId });
  }
  const names = ['GPT-6.3 Astra', 'GPT-6.2 Sol', 'GPT-6.1 Terra', 'GPT-6 Luna'];
  return {
    models: names.map((name) => ({ id: name.toLowerCase().replace(' ', '-'), name })),
    live: true,
    recommended: { main: 'gpt-6.2-sol', fast: null },
  };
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
  emitPreview({ kind: 'stopped', reason: 'Parei.' });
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

/** Uma mensagem no meio da tarefa. Falso quando a tarefa já tinha acabado. */
export async function steerAgent(text: string): Promise<boolean> {
  if (isTauriRuntime()) return invoke<boolean>('steer_agent', { text });
  return false;
}

/** Há algo pela metade no campo: o motor espera antes de clicar ou digitar em outro app. */
export async function setComposing(on: boolean): Promise<void> {
  if (isTauriRuntime()) await invoke('set_composing', { on });
}

export async function newConversation(): Promise<void> {
  if (isTauriRuntime()) await invoke('new_conversation');
}

/** Deixa a IA aberta antes do pedido, para a primeira resposta sair logo. */
export async function prepareAi(): Promise<void> {
  if (isTauriRuntime()) await invoke('prepare_ai').catch(() => undefined);
}

/** Tamanho e posição juntos: um de cada vez faria a barra pular. */
export async function placeBar(
  width: number,
  height: number,
  spot: { x: number; y: number } | null,
  glide: boolean
): Promise<void> {
  if (isTauriRuntime()) {
    await invoke('place_bar', { x: spot?.x ?? null, y: spot?.y ?? null, width, height, glide });
  }
}

const wait = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));

function recordPreview(summary: string, outcome: string, activeApp = 'Finder'): void {
  previewAudit.unshift({
    id: `audit-${previewAudit.length}-${Date.now()}`,
    timestamp: new Date().toISOString(),
    providerId: previewConfig.activeProviderId,
    mode: previewConfig.mode,
    activeApp,
    summary,
    outcome,
    riskFlag: null,
  });
}

const PREVIEW_AGENTS: AgentsView = {
  agents: [{ id: 'a1', name: 'Claude Code', since: '2027-01-01T12:00:00Z', lastSeen: '2027-01-01T15:04:00Z', paused: false }],
  knock: null,
  program: '/Applications/OpenDive.app/Contents/MacOS/opendive-mcp',
};

export async function getAgents(): Promise<AgentsView> {
  return isTauriRuntime() ? invoke<AgentsView>('get_agents') : structuredClone(PREVIEW_AGENTS);
}

/** O sim ou o não da pessoa a um agente. */
export async function answerAgent(id: string, yes: boolean): Promise<void> {
  if (isTauriRuntime()) await invoke('answer_agent', { id, yes });
}

export async function disconnectAgent(id: string): Promise<void> {
  if (isTauriRuntime()) await invoke('disconnect_agent', { id });
  else PREVIEW_AGENTS.agents = PREVIEW_AGENTS.agents.filter((a) => a.id !== id);
}

export async function subscribeKnocks(onKnock: (knock: Knock) => void): Promise<UnlistenFn> {
  return isTauriRuntime() ? listen<Knock>('opendive://agent-knock', (e) => onKnock(e.payload)) : () => undefined;
}

/**
 * Com `answering`, o texto responde à pergunta da última tarefa. Se ela veio de um agente, continua sendo dele.
 * Fora do Mac é faz de conta, só para ver as telas.
 */
export async function startAgentTask(goal: string, answering = false): Promise<void> {
  if (isTauriRuntime()) {
    await invoke('start_agent_task', { goal, answering });
    return;
  }
  const lower = goal.toLowerCase();
  const mode = previewConfig.mode;
  previewAborted = false;
  emitPreview({ kind: 'started', session_id: `demo-${Date.now()}`, goal, mode, provider_name: 'Claude' });
  await wait(120);
  if (previewAborted) return;

  if (lower.includes('1password') || lower.includes('senha')) {
    const reason = 'Não olhei por privacidade: 1Password está na sua lista de bloqueio.';
    recordPreview(reason, 'blocked_privacy', '1Password');
    emitPreview({ kind: 'blocked', reason });
    return;
  }

  emitPreview({
    kind: 'perceived',
    step: 1,
    active_app: 'Finder',
    window_title: 'Mesa',
    elements_count: 4,
    injection_warnings: [],
  });

  const plan = previewPlan(lower, mode);
  emitPreview({ kind: 'saying', turn: 1, text: plan.say });
  await wait(120);
  if (previewAborted) return;
  emitPreview({ kind: 'planned', step: 1, thought: plan.say, action_summary: '', action: plan.action });

  if (plan.irreversible !== undefined) {
    const { action, irreversible } = plan;
    const approved = await new Promise<boolean>((resolve) => {
      previewApprovalResolver = resolve;
      emitPreview({
        kind: 'approval_needed',
        request: {
          requestId: `req-${Date.now()}`,
          reason: '',
          riskLevel: irreversible ? 'high' : 'low',
          irreversible,
          app: '',
          object: null,
          askedOnScreen: null,
          actionSummary: '',
          action,
        },
      });
    });
    if (previewAborted) return;
    if (!approved) {
      recordPreview('Comando no Terminal', 'rejected_by_user');
      emitPreview({ kind: 'stopped', reason: 'Tudo bem, não fiz. Me diga como prefere continuar.' });
      return;
    }
  }

  if (plan.action.type === 'annotate_overlay') {
    emitPreview({ kind: 'overlay_updated', annotations: plan.action.annotations, message: plan.action.message });
  }
  emitPreview({ kind: 'executed', step: 1, action_summary: '', output: plan.output });
  recordPreview(goal, 'completed');
  emitPreview({ kind: 'completed', summary: plan.end, steps: 1 });
}

interface PreviewPlan {
  say: string;
  action: AgentAction;
  output: string;
  end: string;
  /** Presente quando a ação pede autorização. */
  irreversible?: boolean;
}

function previewPlan(goal: string, mode: AppConfig['mode']): PreviewPlan {
  if (mode === 'guide' || goal.includes('mostre')) {
    const message = 'Marquei na tela: é em Arquivo, depois Exportar.';
    const mark = { id: 'm1', shape: 'box' as const, x: 430, y: 204, width: 162, height: 36, label: 'Exportar' };
    return {
      say: message,
      action: { type: 'annotate_overlay', annotations: [mark], message },
      output: message,
      end: message,
    };
  }
  if (goal.includes('apag') || goal.includes('limp')) {
    return {
      say: 'Achei 12 capturas de tela antigas na Mesa.',
      action: {
        type: 'run_shell',
        command: 'rm ~/Desktop/Captura*.png',
        summary: 'Apagar as capturas de tela da Mesa',
      },
      irreversible: true,
      output: '',
      end: 'Apaguei as 12 capturas da Mesa.',
    };
  }
  if (goal.includes('espaço') || goal.includes('terminal')) {
    return {
      say: 'Vou medir as pastas da Mesa.',
      action: { type: 'run_shell', command: 'du -sh ~/Desktop', summary: 'Ver o tamanho da Mesa' },
      irreversible: false,
      output: '18G\t~/Desktop',
      end: 'A Mesa ocupa 18 GB.',
    };
  }
  const url = 'https://www.google.com/search?q=previs%C3%A3o+do+tempo';
  return {
    say: 'Pesquisando a previsão do tempo no Safari.',
    action: { type: 'open_url', url, app_name: 'Safari' },
    output: '',
    end: 'Abri a previsão do tempo no Safari.',
  };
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

/** Onde a setinha do OpenDive deve estar. Vazio quando ela some. */
export async function subscribePointer(handler: (at: { x: number; y: number } | null) => void): Promise<UnlistenFn> {
  return isTauriRuntime()
    ? listen<{ x: number; y: number; turn: number } | null>('opendive://pointer', (e) => handler(e.payload))
    : () => {};
}

/** Traz para a frente o app em que a última tarefa trabalhou. */
export async function showLastApp(): Promise<void> {
  if (isTauriRuntime()) await invoke('show_last_app');
}

/** O motor trouxe a barra de volta para uma tela. */
export async function subscribeBarRescued(handler: () => void): Promise<UnlistenFn> {
  return isTauriRuntime() ? listen('opendive://bar-rescued', () => handler()) : () => {};
}

export async function subscribeFocusCommandBar(handler: () => void): Promise<UnlistenFn> {
  if (isTauriRuntime()) {
    return listen('opendive://focus-command-bar', () => handler());
  }
  return () => {};
}
