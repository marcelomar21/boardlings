# Boardlings

[English](README.md)

**Um painel vivo para os seus agentes de código.** Cada conversa em andamento no [T3 Code](https://github.com/pingdotgg/t3code) vira um cartão, com um bonequinho trabalhando nele. Você vê de relance quem trabalha, quem espera e quem precisa de você.

![O painel em movimento, com agentes inventados: os bonequinhos levam os cartões de uma coluna para outra, e um espera resposta](docs/media/demo.webp)

[Baixe o vídeo](https://github.com/marcelomar21/boardlings/raw/main/docs/media/demo.mp4) (MP4, 20 segundos, sem som).

Ele roda no seu computador. Sem conta, sem nuvem, sem telemetria.

> Funciona com o T3 Code. Não é afiliado ao T3 Code nem endossado por ele.

## Instalar

**macOS e Linux**

```sh
curl -fsSL https://github.com/marcelomar21/boardlings/releases/latest/download/install.sh | sh
```

**Windows** (PowerShell)

```powershell
irm https://github.com/marcelomar21/boardlings/releases/latest/download/install.ps1 | iex
```

O comando baixa um programa só, confere a soma SHA-256, instala na sua pasta de usuário e abre o painel com um exemplo. Não precisa de Rust nem de administrador. Quer ler o script antes? Abra o endereço no navegador.

**Começar vazio** tira o exemplo. Ctrl+C para o painel. Para rodar de novo, abra um terminal novo e digite `boardlings`, ou `boardlings --no-open` para não abrir o navegador. Para atualizar, instale de novo: seus cartões ficam.

## Ligar ao T3 Code

1. Abra o T3 Code.
2. No painel, escolha **Conectar o T3 Code**, e de novo na janela que se abre ao lado.
3. O T3 Code abre a página de aprovação dele. Confira **Read only** (só leitura) por último, logo antes de aprovar: depois que você digita um código, a escolha pode mudar.

Suas conversas tomam o lugar do exemplo em poucos segundos. Se o T3 Code pedir um código, crie um nele, em **Settings, Sharing & access**. Se a aprovação der mais que Read only, o Boardlings recusa e devolve o acesso: conecte de novo.

Se você ligou outras máquinas no T3 Code, os agentes delas também aparecem, cada cartão com o nome da sua máquina. Uma máquina que para de responder mantém os cartões, marcados com a hora do último contato.

T3 Code em outro computador? No painel, cole o endereço `https://` que ele mostra em **Settings, Sharing & access**. `http://` só vale no computador do painel.

Há conversas que não são para o painel? Em **T3 Code**, ou com `boardlings t3 leave-out`, escolha o que fica fora, também antes de conectar: por projeto, pelo começo do título ou tudo o que não está em andamento. Nada delas é guardado. Veja [o que fica fora do painel](docs/t3-code.md#what-stays-off-the-board), em inglês.

Para desligar, escolha **Desconectar** no painel ou rode `boardlings disconnect`. Isso apaga o acesso e os cartões que vieram do T3 Code. Você também pode revogar no T3 Code, na mesma página de configurações.

## Usar sem o T3 Code

Crie seus próprios cartões no painel. Qualquer agente que fale MCP também pode mover cartões:

```sh
boardlings key new meu-agente
```

Aponte o agente para `http://127.0.0.1:4747/mcp`, com a chave no cabeçalho `Authorization: Bearer <chave>`. Se a porta 4747 estiver ocupada, o painel usa a próxima livre: `boardlings status` mostra qual. O agente vê e muda os cartões do painel, menos os que vieram do T3 Code: para isso, crie a chave com `--with-t3`. Os detalhes estão em [docs/api.md](docs/api.md) (em inglês).

## O painel

Quatro colunas, da esquerda para a direita:

| Coluna | O que fica nela |
|---|---|
| **A fazer** | O que ninguém começou. O que precisa de você fica no topo, com uma marca vermelha |
| **Fazendo** | O que um agente está fazendo, com o bonequinho dele, o passo em que está e, quando o agente diz, quanto já andou. O agente que parou para perguntar algo a você continua aqui, em vermelho |
| **Pronto** | O que terminou e espera você olhar, com o resultado em poucas palavras |
| **Entregue** | O que você aprovou, o mais recente primeiro. O **Arquivo** fica aqui |

**Aprovar**, num cartão de **Pronto**, manda o cartão para **Entregue**. **Aprovar 4**, no topo da coluna, manda todos de uma vez, e **Desfazer** traz de volta. Arrastar um cartão de **Pronto** para **Entregue** também aprova. Nada entra em **Pronto** à mão: só o que ficou pronto.

À esquerda, quatro números: entregues hoje, agentes ativos, cartões para aprovar e o que precisa de você. O último é um botão: deixa no painel só o que precisa de você. Abaixo, a **Equipe**: cada agente com um anel que se enche conforme o trabalho anda, ou pontilhado quando ninguém sabe quanto falta. Com até seis agentes, cada um diz o que está fazendo. Com mais, aponte para um, ou chegue nele pelo teclado, para ler. Quem saiu para um cartão deixa uma sombra no lugar. Depois vêm as **Últimas 24 horas**: o que foi entregue em cada hora, em barras, e quantos agentes estavam ativos, em linha.

No telefone aparece uma coluna por vez, com as quatro embaixo.

## Trabalho para um agente

O cartão novo pergunta para quem ele é. **Para mim** é um lembrete. **Para um agente** pergunta também o que entregar, com um exemplo. Se faltar algo, o cartão fica como rascunho no topo de **A fazer**, com a marca **Precisa de você**, e nada do que você escreveu se perde. Completo, ele se junta ao resto de **A fazer**, e um agente pode pegar: diga ao seu para usar `queue_take`. Dois agentes nunca pegam o mesmo cartão.

Um cartão também pode ter prazo, próximo passo, quem ele espera, responsável e etiquetas. Eles só aparecem quando preenchidos.

Abra um cartão para conversar sobre ele com seus agentes e ver o histórico: o que mudou, quem mudou e quando. Na coluna **Entregue**, **Arquivo** guarda o que já terminou, fora do caminho. Dá para buscar e trazer de volta, e nada vai para lá sozinho.

O botão com os controles, no topo, abre **Configurar o espaço**: o que um cartão para agente precisa dizer, quais cartões só você resolve, quais etiquetas não aparecem no cartão fechado, e se concluir um cartão pede uma prova, um link ou uma frase. O mesmo pelo terminal:

```sh
boardlings space set main --ask context --ask deliver --ask "Orçamento: Até 200"
boardlings space set main --owner Ana --person-tag precisa-ana
boardlings space set main --proof on
boardlings space set main --hide-tag 'tamanho-*' --hide-tag rascunho
```

Com o segundo, um cartão com a etiqueta `precisa-ana` e Ana como responsável ganha a marca **Precisa de você** e fica fora da fila. Um agente não consegue começar, concluir nem tirar a etiqueta. Para passar o cartão aos agentes, abra-o e escolha **A fazer** como coluna.

Com o último, um cartão fechado não mostra `rascunho` nem as etiquetas que começam com `tamanho-`. Elas continuam no cartão aberto, no arquivo e na busca. Mantenha as aspas, senão o terminal interpreta o `*`. `--hide-tag none` volta a mostrar todas. No cartão fechado cabem duas etiquetas, e `+3` diz quantas mais ele tem.

O que precisa de você começa pelo que está atrasado ou vence hoje. Depois vêm os próximos prazos, o que só você resolve e o resto. O agente que parou à espera da sua resposta continua em **Fazendo**, logo abaixo dos que estão trabalhando. O cartão que você está usando fica onde está até você sair dele.

## Erros dos seus programas

Deixe um programa que vigia erros criar cartões no painel. Ele usa uma porta: uma senha que cria cartões de erro e não faz mais nada. Ele não lê o painel.

```sh
boardlings door new loja        # mostra a senha, uma vez
curl http://127.0.0.1:4747/door/errors \
  -H "Authorization: Bearer $DOOR_PASSWORD" \
  -H "Content-Type: application/json" \
  -d '{"fingerprint": "pagamento/demora", "title": "Pagamento: o banco demorou a responder"}'
```

O mesmo erro de novo soma no cartão dele, em vez de criar outro. Chaves, senhas, e-mails, telefones e números de documento saem antes de qualquer coisa ser guardada. Você também cria portas em **Configurar o espaço**. [Como as portas funcionam](docs/doors.md) (em inglês).

## Mais de um espaço

Separe casa e trabalho: cada espaço é um painel próprio, com cartões, agentes e arquivo próprios.

```sh
boardlings space new "Studio"                 # mostra o id: studio
boardlings key new meu-agente --space studio  # este agente só abre esse espaço
boardlings space list
boardlings space rename studio "Gráfica"
boardlings space delete studio                # pergunta antes; cartões e chaves vão junto
```

Com dois ou mais, eles aparecem no topo do painel, com quantos cartões estão com você em cada um. **Tudo** junta os espaços, só para você: um agente nunca vê outro espaço, nem sabe que ele existe. Os cartões que você já tinha ficam no espaço principal. Em **T3 Code** você escolhe para onde vai cada projeto; os outros vão para o principal.

## Privacidade

- O painel só escuta em `127.0.0.1`: outros computadores não chegam a ele. Outras contas deste mesmo computador chegam: se ele é compartilhado, pare o painel e abra com `boardlings --require-key`.
- Do T3 Code ele lê título, estado, datas, projeto, modelo e links de pull request de cada conversa. **Ele nunca lê suas mensagens.** Veja [docs/t3-code.md](docs/t3-code.md) (em inglês).
- Ele usa três ferramentas do T3 Code, para listar conversas, projetos e máquinas ligadas. Pede só acesso de leitura e recusa qualquer coisa além disso.
- A chave de acesso fica em um arquivo que só você pode ler.
- **O Boardlings não envia nada para fora**: sem telemetria e sem busca de atualização. Só com `--sign-in`, em um servidor, ele também pergunta ao provedor de contas que você escolheu quem está entrando. Um agente a quem você der uma chave pode ler o painel, e o que ele lê vai para onde esse agente mandar.

## No seu servidor

`boardlings --host <endereço>` também escuta nesse endereço e pede uma chave de acesso, mostrada uma vez. A conexão é HTTP puro: use só em uma rede em que você confia.

Para chegar a ele de fora, ponha um proxy com HTTPS no mesmo computador e diga ao Boardlings qual é o endereço:

```sh
boardlings --public-url https://board.example.com
```

Ele continua escutando só em `127.0.0.1`, pede a chave de acesso e aceita só esse endereço. O proxy precisa repassar o `Host` que recebeu e não pode segurar `/api/live`, que fica aberto. **Nunca faça o proxy reescrever o `Host` nem tirar o `Origin` para escapar de um 403**: isso esconde qual site está pedindo, e é essa conferência que barra os outros sites.

Com `--sign-in`, cada pessoa entra com a própria conta, de qualquer provedor OpenID Connect, e cada convidado abre só os espaços que você escolher. [docs/server.md](docs/server.md) (em inglês) mostra o caminho inteiro: o proxy, as contas, as pessoas e as cópias.

## Cópias

```sh
boardlings backup /backup      # copia todos os espaços para uma pasta nova lá, mesmo com o painel aberto
boardlings restore /backup/boardlings-20270115-031500
```

A cópia é conferida antes de o comando dizer que terminou. Ela não leva sessão, nem o token do T3 Code, nem segredo. O `restore` só funciona onde ainda não há painel.

## "Desenvolvedor não identificado"

Os programas não são assinados. Os comandos acima normalmente instalam sem aviso. Se você baixar o arquivo pelo navegador, o macOS ou o Windows pode bloquear. No macOS, libere em **Ajustes do Sistema, Privacidade e Segurança**. No Windows, escolha **Mais informações** e depois **Executar assim mesmo**. Faça isso só se o arquivo veio desta página.

Assinar custa dinheiro: [99 dólares por ano](https://developer.apple.com/programs/) na Apple. Na Microsoft são [cerca de 10 dólares por mês](https://azure.microsoft.com/en-us/products/artifact-signing), e pessoa física só contrata em alguns países.

## Remover

Pare o Boardlings primeiro e escolha um:

```sh
boardlings uninstall          # mantém seus cartões
boardlings uninstall --purge  # apaga seus cartões também
```

A versão 0.1.0 não conhece os espaços: se você voltar a ela, o `--purge` dela deixa os arquivos `space-*.db` na pasta que mostrar. Apague-os você.

Os dois apagam o programa e as linhas que o instalador pôs no arquivo do seu shell. No Windows, `%LOCALAPPDATA%\Boardlings\bin` continua no PATH: tire nas variáveis de ambiente da sua conta.

## Ajuda

Comece por `boardlings status`, em outro terminal. Com o painel aberto e o T3 Code ainda não conectado, ele começa com:

```text
Board: running at http://127.0.0.1:4747
T3 Code: not connected
```

- **`Board: not running`** (o painel não está aberto): digite `boardlings` e deixe esse terminal aberto.
- **"O T3 Code não foi encontrado"**, no painel: abra o T3 Code neste mesmo computador e escolha **Procurar de novo**. Se ele roda em outro lugar, cole o endereço ali.
- **O T3 Code pede um código**: crie um no T3 Code, em **Settings, Sharing & access**, e digite na página do T3 Code. O Boardlings nunca pede esse código.
- **O terminal não encontra `boardlings`**: logo depois de instalar, abra um terminal novo. Se ainda falhar, rode `~/.local/bin/boardlings`, ou `& "$env:LOCALAPPDATA\Boardlings\bin\boardlings.exe"` no PowerShell.

Continua travado? [Abra uma issue](https://github.com/marcelomar21/boardlings/issues/new/choose) com o seu sistema, a versão (`boardlings --version`) e o que apareceu. Antes, esconda nomes, endereços e chaves.

## Contribuir

Ideias, defeitos e pull requests são bem-vindos: comece por [CONTRIBUTING.md](CONTRIBUTING.md) (em inglês). Primeira vez aqui? Escolha uma [good first issue](https://github.com/marcelomar21/boardlings/issues?q=is%3Aissue+is%3Aopen+label%3A%22good+first+issue%22). Achou um problema de segurança? Veja [SECURITY.md](SECURITY.md) (em inglês).

[Licença MIT](LICENSE).
