import { render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, it } from 'vitest';
import { App } from '../App';

describe('OpenDive Desktop App', () => {
  it('renders command center and allows switching operating modes', async () => {
    const user = userEvent.setup();
    render(<App />);

    expect(await screen.findByRole('heading', { name: /Central de Comando/i })).toBeInTheDocument();
    const guideBtn = screen.getByRole('button', { name: /Guia Visual/i });
    await user.click(guideBtn);
    expect(guideBtn).toHaveAttribute('aria-pressed', 'true');
  });

  it('draws overlay annotations in Guide Mode without executing clicks', async () => {
    const user = userEvent.setup();
    render(<App />);

    await screen.findByRole('heading', { name: /Central de Comando/i });
    await user.click(screen.getByRole('button', { name: /Modo Guia: mostrar Layer Mask/i }));
    await user.click(screen.getByRole('button', { name: /Executar/i }));

    await waitFor(
      () => {
        expect(screen.getByText(/1\. Menu Layer Mask/i)).toBeInTheDocument();
        expect(screen.getByText(/2\. Export PNG/i)).toBeInTheDocument();
      },
      { timeout: 3000 }
    );
  });

  it('blocks execution immediately when privacy blocklist is triggered', async () => {
    const user = userEvent.setup();
    render(<App />);

    await screen.findByRole('heading', { name: /Central de Comando/i });
    await user.click(screen.getByRole('button', { name: /Testar bloqueio de privacidade/i }));
    await user.click(screen.getByRole('button', { name: /Executar/i }));

    await waitFor(
      () => {
        expect(screen.getByText(/Bloqueado pela camada de segurança/i)).toBeInTheDocument();
      },
      { timeout: 3000 }
    );
  });

  it('opens ProviderHub showing Subscriptions (CLIs), Direct APIs, and Local Ollama and switches active provider', async () => {
    const user = userEvent.setup();
    render(<App />);

    await screen.findByRole('heading', { name: /Central de Comando/i });
    await user.click(screen.getByRole('button', { name: /Provedores/i }));

    expect(
      await screen.findByRole('heading', { name: /Suas Assinaturas/i })
    ).toBeInTheDocument();
    expect(screen.getAllByText(/Claude Pro \/ Max/i).length).toBeGreaterThan(0);
    expect(screen.getAllByText(/ChatGPT Plus \/ Pro/i).length).toBeGreaterThan(0);
    expect(screen.getAllByText(/Google AI \/ Gemini/i).length).toBeGreaterThan(0);
    expect(screen.getAllByText(/Ollama \/ MLX Local/i).length).toBeGreaterThan(0);

    const useLocalBtn = screen.getByRole('button', { name: /Usar Local/i });
    await user.click(useLocalBtn);

    await waitFor(() => {
      expect(screen.getByRole('status')).toHaveTextContent(/Ollama/i);
    });
  });

  it('opens native confirmation dialog before executing a shell command in Copilot mode', async () => {
    const user = userEvent.setup();
    render(<App />);

    await screen.findByRole('heading', { name: /Central de Comando/i });
    await user.click(screen.getByRole('button', { name: /Comando híbrido \(Terminal\)/i }));
    await user.click(screen.getByRole('button', { name: /Executar/i }));

    expect(
      await screen.findByRole('heading', { name: /Confirmar ação sensível/i }, { timeout: 3000 })
    ).toBeInTheDocument();

    const dialog = document.getElementById('approval-dialog') as HTMLDialogElement;
    dialog.close('approve');

    await waitFor(
      () => {
        expect(screen.getByText(/Tarefa concluída/i)).toBeInTheDocument();
      },
      { timeout: 3000 }
    );
  });

  it('allows adding a custom app to the Privacy Blocklist in SafetyGuard', async () => {
    const user = userEvent.setup();
    render(<App />);

    await screen.findByRole('heading', { name: /Central de Comando/i });
    await user.click(screen.getByRole('button', { name: /Segurança/i }));

    const input = await screen.findByLabelText(/Aplicativos bloqueados/i);
    await user.type(input, 'Banco Inter');
    await user.click(screen.getAllByRole('button', { name: /Adicionar/i })[0]);

    expect(
      await screen.findByRole('button', { name: /Remover Banco Inter/i })
    ).toBeInTheDocument();
  });

  it('shows native macOS permission diagnostics and keyboard shortcuts', async () => {
    const user = userEvent.setup();
    render(<App />);

    await screen.findByRole('heading', { name: /Central de Comando/i });
    await user.click(screen.getByRole('button', { name: /^macOS$/i }));

    expect(
      await screen.findByRole('heading', { name: /Permissões Nativas do macOS/i })
    ).toBeInTheDocument();
    expect(screen.getByText(/Gravação de Tela/i)).toBeInTheDocument();
    expect(screen.getByText(/Acessibilidade/i)).toBeInTheDocument();
  });
});
