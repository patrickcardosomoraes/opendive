# Ferramentas para deixar o OpenDive mais rápido

Levantamento de 31/12/2026, só para escolher. Nada aqui foi contratado, e nenhuma conta foi criada. Preços em dólar por milhão de tokens, lidos nas páginas oficiais.

## Já em uso, sem custo

- **Acessibilidade do macOS:** dá o nome e o lugar de cada botão, sem imagem. É a leitura principal do app.
- **Pedidos simples sem IA:** "abra o Safari e pesquise X" e "abra o Notas" são resolvidos no próprio Mac.
- **Sua assinatura:** o Claude agora fica aberto durante a conversa, com o modelo rápido.

## Opções

O custo por passo é uma estimativa: cerca de 3.400 tokens de entrada e 120 de saída, sem imagem.

| Ferramenta | O que acelera | Preço | Cerca de 1.000 passos | Grátis | A tela sai do Mac? | Usada para treino? |
| --- | --- | --- | --- | --- | --- | --- |
| Gemini 3.5 Flash-Lite, com chave | A resposta da IA, com texto e imagem | 0,30 entrada, 2,50 saída | US$ 1,30 | Sim, com limite | Sim | Na grátis, sim. Na paga, não |
| Groq com Qwen 3.8 27B | A resposta da IA. Até 3 imagens | 0,80 entrada, 4,00 saída | US$ 3,20 | A página mostra 100 pedidos por dia | Sim. Não guarda por padrão, só até 30 dias se houver erro ou abuso | A página não diz |
| Jev, da TypeSafe | Só a escolha do próximo botão | 0,042 entrada, saída grátis | US$ 0,15 | Não achei | Sim. O prazo não é publicado, e dá para pedir que nada seja guardado | Não |
| Ollama com Qwen3-VL | Tira a internet do caminho, mas depende do Mac | Grátis, licença Apache 2.0 | 0 | Sempre | Não | Não |

Observações:

- **Gemini:** já funciona no OpenDive em Ajustes, IA. Para usar com a sua tela de verdade, só a versão paga, porque a grátis usa o conteúdo para melhorar os produtos do Google.
- **Groq:** o modelo está em prévia e pode mudar. Precisa de um provedor novo no app.
- **Ollama:** já funciona no OpenDive. O modelo de 4B ocupa 3,3 GB. Em um MacBook Air, pode ser mais lento que a nuvem: só medindo.

## Jev, com mais cuidado

Ele não escreve texto. Recebe opções e devolve qual escolher e com que confiança. Isso combina com uma parte do que o OpenDive faz.

Desenho em duas partes:

1. O Claude entende o pedido, conversa, escreve textos e monta o plano.
2. O Jev recebe a lista numerada de botões da tela e escolhe o próximo.
3. Com confiança baixa, a escolha volta para o Claude.

A confiança do Jev nunca substitui a sua autorização nem a lista de bloqueio. As duas são conferidas depois da escolha, pelo próprio OpenDive.

O que falta saber: a qualidade em português, que a documentação não cita, e o tempo real daqui do Brasil. Os 240 a 280 ms que circulam são medição de terceiros. A leitura de imagem dele é experimental, então ele só receberia nomes de botões.

Para testar, você criaria a conta em typesafe.ai, geraria uma chave e a salvaria nos Ajustes. Antes de usar com dados reais, pediria ao suporte deles a retenção zero.

## Recomendação

1. Testar primeiro o motor novo com a sua assinatura. Não custa nada.
2. Se ainda parecer lento, testar o Gemini 3.5 Flash-Lite com chave paga: já está pronto no app.
3. Deixar o Jev para depois de medir no seu Mac. Ele só ajuda em tarefas com muitos cliques, e é o que mais precisa de prova.

## Fontes

- Gemini: https://aistudio.google.com/docs/models/gemini-3.5-flash-lite
- Groq: https://console.groq.com/docs/model/qwen/qwen3.8-27b, https://console.groq.com/docs/rate-limits e https://console.groq.com/docs/your-data
- Jev: https://typesafe.ai/pricing, https://docs.typesafe.ai/models e https://help.typesafe.ai/articles/5974925716-how-is-submitted-data-used-or-retained
- Qwen3-VL: https://ollama.com/library/qwen3-vl:4b
