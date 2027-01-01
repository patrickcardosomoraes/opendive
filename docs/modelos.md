# Qual modelo usar em cada IA

Comparação de 31/12/2026, para o OpenDive já vir com o modelo certo. Em Ajustes, IA, ele aparece com a etiqueta "recomendado".

## Escolha

| IA | Principal | Passos simples | Por quê | O que se perde |
| --- | --- | --- | --- | --- |
| ChatGPT e OpenAI | GPT-6.2 Sol | o mesmo | É o que responde mais cedo dos que são inteligentes o bastante | Gasta mais do limite do plano que o Terra e o Luna |
| Claude | Opus 5.6 | Sonnet 5.6 | O Sonnet começa a responder junto com o Haiku e acerta bem mais. O Opus fica para o que não deu certo de primeira | Gasta mais do limite do plano que o Haiku |
| Gemini com chave | Gemini Helium | o mesmo | Mais inteligente que o Flash-Lite e responde um pouco antes | Custa cerca de 5 vezes o Flash-Lite por texto lido |

Os três eram outros até a 1.3: GPT-6.1 Terra com GPT-6 Luna, Sonnet com Haiku, e Gemini 3.5 Flash-Lite.

## Medições

Do Artificial Analysis, independente, na API de cada empresa, no nível de esforço baixo, que é o que o OpenDive pede. Páginas lidas em 30 e 31/12/2026. O índice é de inteligência geral, não de uso de computador.

| Modelo | Índice | Primeira resposta |
| --- | --- | --- |
| GPT-6.2 Sol | 36 | 1,4 s |
| GPT-6.1 Terra | 25 | 2,6 s |
| GPT-6 Luna | 9 | não achei no nível baixo |
| Claude Opus 5.6 | 59 | 10,3 s |
| Claude Sonnet 5.6 | 46 | 7,5 s |
| Claude Haiku 5.5 | 17 | 7,6 s |
| Gemini Helium | 25 | 3,4 s |

Uso de computador, no teste OSWorld 2.1, com esforço máximo. São números dos próprios fabricantes, sem conferência de fora:

- **OpenAI:** GPT-6.1 Terra 74,2%. Do GPT-6.2 Sol não achei número.
- **Anthropic:** Opus 5.6 89,9%, Sonnet 5.6 89,1%, Haiku 5.5 72,4%. Na mesma comparação, o GPT-6 Luna fez 48,9%.
- **Google:** não achei número do Gemini Helium.

## O que falta saber

- **Na assinatura não foi medido.** Os tempos acima são da API. Pela assinatura, o ChatGPT ainda abre o programa a cada passo, o que soma tempo. Só dá para medir com a conta da pessoa.
- **Seu plano pode não ter o recomendado.** Quando a IA recusa um modelo recomendado, o OpenDive usa o próximo até o app fechar: Sol, depois Terra, depois Luna, e Opus, depois Sonnet. Um modelo fora dessa lista nunca é trocado.
- **Formato da resposta e leitura de imagem em português** não têm medição pública que sirva para cá.

## Gemini com a conta Google

O Google trocou o Gemini CLI pelo Antigravity CLI nas contas pessoais em junho de 2026, então esse caminho pode não responder. Ele fica no app para quem ainda tem acesso, sem recomendação. Para usar o Gemini, o caminho certo hoje é a chave de API. O Helium tem versão grátis, mas nela o Google usa o conteúdo para melhorar os produtos dele.

## Fontes

- https://artificialanalysis.ai/models/releases/gpt-6-1-terra
- https://artificialanalysis.ai/providers/anthropic
- https://artificialanalysis.ai/models/gemini-helium
- https://llm-stats.com/blog/research/gpt-6-1-terra-launch
- https://aistudio.google.com/docs/whats-new-gemini-helium
- https://www.marktechpost.com/2026/12/23/google-gemini-helium-release/ (preço)
- https://learn.chatgpt.com/docs/models.md
