import type { AppConfig, CliBridgeStatus, ProviderKind, ProviderProfile } from '../types/opendive';

interface AiCopy {
  name: string;
  via: string;
}

/**
 * Nomes curtos para a tela, por tipo. O nome completo continua no arquivo de configuração,
 * que quem já usa o app tem salvo no Mac.
 */
const AI_COPY: Record<ProviderKind, AiCopy> = {
  claude_code_cli: { name: 'Claude', via: 'Sua assinatura Pro ou Max' },
  codex_cli: { name: 'ChatGPT', via: 'Sua assinatura Plus ou Pro' },
  gemini_cli: { name: 'Gemini', via: 'Sua conta Google' },
  gemini_api: { name: 'Gemini', via: 'Chave de API do Google' },
  anthropic_api: { name: 'Claude', via: 'Chave de API da Anthropic' },
  open_ai_api: { name: 'OpenAI', via: 'Chave de API da OpenAI' },
  open_router_api: { name: 'OpenRouter', via: 'Uma chave para vários modelos' },
  ollama_local: { name: 'Ollama', via: 'Roda no seu Mac, sem internet' },
};

export function aiCopy(provider: ProviderProfile): AiCopy {
  return AI_COPY[provider.kind] ?? { name: provider.name, via: provider.description };
}

export interface AiReadiness {
  ready: boolean;
  label: string;
}

export function aiReadiness(provider: ProviderProfile, clis: CliBridgeStatus[]): AiReadiness {
  if (provider.authMethod === 'api_key') {
    return provider.hasApiKey
      ? { ready: true, label: 'Chave salva' }
      : { ready: false, label: 'Falta a chave' };
  }
  if (provider.authMethod === 'subscription_cli') {
    const cli = clis.find((c) => c.providerId === provider.id);
    if (cli?.installed && cli.outdated) return { ready: false, label: 'Falta atualizar' };
    // Instalado não garante login: o app só descobre isso na primeira tarefa.
    return cli?.installed
      ? { ready: true, label: 'Instalado' }
      : { ready: false, label: 'Falta instalar' };
  }
  return { ready: true, label: 'Precisa estar aberto' };
}

export function activeProvider(config: AppConfig): ProviderProfile | undefined {
  return config.providers.find((p) => p.id === config.activeProviderId);
}
