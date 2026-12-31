# MAPA do Coucou BR

Onde fica cada funcionalidade do **Coucou BR** (fork `lgsMangolt/coucou`, ramo `ptbr-whatsapp-sugestao`), como chegar nela e como testar. O mapa cobre a versão Windows (`windows/`), que é a que roda na loja. A versão Mac (`NotchBuddy/`) é a original e não está mapeada aqui. A lista de versões fica em [windows/VERSOES-BR.md](windows/VERSOES-BR.md), e o que a versão Windows faz igual à original está em [windows/README.md](windows/README.md).

## Rodar, testar e instalar

| O quê | Comando (dentro de `windows/`) |
|---|---|
| Rodar em desenvolvimento | `npm install` e depois `npm run tauri dev` |
| Testes do Rust (todos) | `cd src-tauri` e depois `cargo test -j 2 -p coucou` (para gastar menos disco: `CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0`) |
| Testes de uma parte | `cargo test -j 2 -p coucou whatsapp::orders` (troque pelo módulo) |
| Testes do TypeScript | `npm test` e a checagem de tipos `npx tsc --noEmit -p .` |
| Novidades da versão (14 idiomas) | `python ../scripts/test-whats-new.py` (cada texto com no máximo 110 caracteres) |
| Gerar o instalador | `npm run pack`: sai em `release/Coucou-BR-<versão>-<nome>-setup.exe` |
| Instalar | `powershell -ExecutionPolicy Bypass -File scripts\instalar-br.ps1 -Instalador release\Coucou-BR-setup.exe` |
| Regressão do robô de pedidos (custa API) | `python evals/pedidos/avaliar.py <system.txt> <modelo>` e `evals/grafica/avaliar.py` |

O `npm run pack` apaga `node_modules` e `target/release/coucou-hook.exe` no fim. Antes de testar de novo, rode `cargo build --release -p coucou-hook` e `npm install`.

**Registro de execução:** `%LOCALAPPDATA%\Coucou\coucou.log`. As linhas `whatsapp: …` dizem o que foi respondido sozinho e por que algo ficou no cartão.

## Ilha e tela

| Funcionalidade | Onde fica no código | Como chegar na tela | Como testar |
|---|---|---|---|
| Ilha no topo do monitor, aberta e fechada | `src-tauri/src/island.rs` (`apply_geometry`), `src/island/island.ts` | Topo do monitor escolhido; clique abre | `cargo test island` |
| Arrastar a ilha (0.29) | `island.rs` (`drag`, `offset_x`, `offset_of`), `island.ts` (`islandPress`, `grabsPointer`), configuração `islandOffset` em `settings.rs` | Segure numa parte vazia da ilha (fora do Mochi e dos botões) e arraste pelo topo de qualquer monitor | `cargo test island::display_tests` e na mão |
| Escolher o monitor | `island.rs` (`target_monitor`, `monitor_choices`) | Configurações → Geral → "A ilha fica na" (volta a centralizar) | `cargo test island::display_tests` |
| Mochi na área de trabalho | `src-tauri/src/desktop.rs`, `src/island/desktop.ts` | Arraste o Mochi para fora da ilha | `cargo test desktop` |
| Modos (Trabalho, Descanso, Música) e linha "Ligar" | `src/core/modes.ts`, `src/views/modes-strip.ts`, `src/settings/modes.ts` | Seletor no cabeçalho da ilha; Configurações → Modos | `npm test` |
| Pílulas BR: YouTube Music, Impressoras, Gmail, Tarefas, Bloco de notas | `src-tauri/src/{ytmusic,printers,gmail}.rs`, `src/views/{ytmusic,printers,gmail,todo,pad}.ts` | Ligar a pílula no modo e clicar nela | `cargo test printers`, `cargo test gmail` |
| Vigia (reabre se o Coucou travar) | `windows/scripts/vigia.ps1` e `vigia-instalar.ps1`, marca `fechado.flag` | Tarefa do Windows `CoucouBR-Vigia` (a cada 2 min) | Fechar pela bandeja não reabre; matar o processo reabre |

## WhatsApp (conta da loja e conta pessoal)

O mesmo módulo `src-tauri/src/whatsapp/` é compilado duas vezes. `whatsapp2` (`SECOND=true`) é a conta pessoal e **nunca responde sozinha**. O WhatsApp passa pelo GOWA (`whatsapp/process.rs`, `gateway.rs`, `webhook.rs`, este último só em 127.0.0.1).

| Funcionalidade | Onde fica no código | Como chegar na tela | Como testar |
|---|---|---|---|
| Conversas, sugestão de resposta e envio | `whatsapp/mod.rs` (`whatsapp_send`, `try_send`), `whatsapp/suggest.rs`, `src/views/whatsapp.ts` | Pílula WhatsApp → abrir a conversa → sugestão no campo, Enter envia | `cargo test whatsapp::` |
| Instalar e conectar o GOWA (QR) | `whatsapp/install.rs`, `process.rs`, `src/settings/whatsapp.ts` | Configurações → WhatsApp | Na mão |
| Anotação de dinheiro (planilha) | `whatsapp/ledger.rs`, `whatsapp_ledger_save` | Escreva "gastei 35 mercado" na conversa com você mesmo ou no grupo → cartão → salvar | `cargo test whatsapp::ledger` |
| Ignorar grupos grandes | `whatsapp_set_group_limit` | Configurações → WhatsApp | `cargo test whatsapp::` |
| "Responder na hora" (chave) | `whatsapp_set_reply_now` em `mod.rs` | Cartão do WhatsApp na ilha | Na mão |
| Aviso de queda do WhatsApp da loja | `mod.rs` (`watch_link`, `down_step`) | Chega no seu número pela conta pessoal depois de 10 min sem conexão | `cargo test whatsapp::tests::the_owner_is_told_once` |
| Quem ficou sem resposta enquanto o Coucou estava fechado | `mod.rs` (`catch_up`), `orders::waiting` | Mensagem no seu WhatsApp ao abrir depois de 30 min ou mais | `cargo test waiting` |
| Horário da loja e aviso de fechado | `whatsapp/horario.rs`, `mod.rs` (`closed_notice`, `trip_step`) | Cliente que escreve no almoço, à noite ou no fim de semana; na quarta pergunta se a sexta é só de manhã (`horario.json`) | `cargo test whatsapp::horario` |
| Áudio: pede por escrito | `mod.rs` (`answer_audio`), `orders::AUDIO_REPLY` | Cliente manda áudio | `cargo test voice_note` |

## Pedidos de impressão (balcão)

A configuração fica em `pedidos.json` (ao lado de `settings.json`), com a tabela de preços, as impressoras, `responder_sozinho`, `silencio_minutos`, `avisar_numero`, `pix_chave` e `grafica_grupo`. Regra da casa: **o código decide e o modelo só lê**. Preço, travas e envio são código.

| Funcionalidade | Onde fica no código | Como chegar na tela | Como testar |
|---|---|---|---|
| Ler o pedido e montar o orçamento pela tabela | `whatsapp/orders.rs` (`read_order` em `mod.rs`, `fit`, `table_answer`, `Asked`) | Cliente manda arquivo e pedido → cartão "Pedido de impressão" | `cargo test whatsapp::orders`; casos reais em `evals/pedidos/` |
| Contar as páginas (PDF e .docx) | `orders::count_pages`, `orders::docx_pages`, `mod.rs::count_pages` | Automático: aparece "[arquivo: x, N páginas]" na leitura | `cargo test the_pages_of_a_word_file` |
| Perguntar o que falta | `orders.rs` (`Kind::Question`), `mod.rs::answer_alone` | Cartão com a pergunta; vai sozinha se `responder_sozinho` | `cargo test whatsapp::orders` |
| Travas do envio sozinho | `mod.rs::answer_alone` e `send_alone`: no máximo 4 por hora (`AUTO_PER_HOUR`), 2 perguntas em 30 min ou 3 se o cliente responde em texto (`MAX_QUESTIONS`, `orders::answered_since_coucou`), nunca o mesmo texto duas vezes, fica quieto se você escreveu (`you_answered`, `took_over`) | Motivo no log: "print order left on the card: …" | `cargo test a_customer_answering_each_question` |
| Esperar a vez de enviar | `mod.rs` (`send_auto`, `SendFail`): até 30 tentativas a cada 3 s | Log "could not send …" se falhar | `cargo test whatsapp::` |
| Tamanhos, junção A3 e peça menor que cabe mais | `orders.rs` (`size`, `tighter`, `per_sheet`) | Orçamento diz "Se puder ser 14,5×20…" | `cargo test a_little_smaller_size` |
| Resolução da foto | `orders.rs` (`image_pixels`, `dpi`, `LOW_DPI`), `mod.rs::check_resolution` | Aviso de letras embaçadas abaixo de 150 dpi | `cargo test a_little_smaller_size_is_offered_and_a_blurry_picture` |
| Folha A4 com peças repetidas e prova | `whatsapp/folha.rs`, `mod.rs` (`prepare_sheet`, `send_proof`) | Cartão de flyer, cartão ou etiqueta com PDF de 1 página → prova em PDF ao cliente | `cargo test whatsapp::folha` |
| Comprovante Pix e impressão sozinha | `mod.rs` (`read_receipt`, `print_order`, `run_print`), `whatsapp/print.ps1`, `printers.rs` | Cliente diz "sim" e manda o comprovante → imprime até 10 folhas de sulfite | `cargo test receipt` |
| Pergunta solta e "Para responder" | `mod.rs::read_question`, `memoria.rs` (`pending_in`) | Nota `Para responder` no cofre; a sua `Resposta:` vai ao próximo cliente | `cargo test memoria` |
| "Oi" de cliente novo | `orders.rs` (resposta curta no tom do cliente) | Primeira mensagem de quem a loja nunca escreveu | `cargo test whatsapp::orders` |

## Gráfica parceira (grupo)

| Funcionalidade | Onde fica no código | Como chegar na tela | Como testar |
|---|---|---|---|
| Ficha de produção dos serviços do grupo | `whatsapp/grafica.rs`, `mod.rs::read_jobs` | Mensagens no grupo `grafica_grupo` → cartão do serviço depois de 90 s de silêncio | `cargo test whatsapp::grafica`; `evals/grafica/` |
| Montagem no CorelDRAW | `whatsapp/montar.ps1`, `mod.rs` (`build_montage`, `montage`) | .cdr confirmado → `Documentos\Coucou\Gráfica\OS …` | Na mão, com o Corel instalado |
| Imprimir as vias | `mod.rs` (`print_job_via`, `remind_via`, `whatsapp_job_action`) | Cartão do serviço → "Imprimir 1ª via" | Na mão |

## Memória (cofre do Obsidian)

O cofre fica em `Documentos\Coucou\Memória` (`memoria.rs::vault`). Só a conta da loja grava nele.

| Funcionalidade | Onde fica no código | Como chegar na tela | Como testar |
|---|---|---|---|
| Nota por cliente com pedidos e as últimas 20 mensagens | `memoria.rs` (`render`, `remember_conversation`, `KEPT_MESSAGES`) | `Memória\Clientes\<nome> (final XXXX).md`; a parte "Notas" é sua e o Coucou nunca apaga | `cargo test the_last_20_messages` |
| Ler a nota antes de responder | `memoria.rs::context`, `mod.rs::recall_customer` | Automático | `cargo test memoria` |
| Fatos da loja (endereço, Pix, horário) | nota `Loja` do cofre, lida pela sugestão | Editar a nota `Loja` | `cargo test memoria` |
| Registro de pedidos para o Quadro | `.coucou/pedidos-eventos.jsonl` no cofre (uma linha por mudança de estado) | O Quadro de pedidos (porta 8795) lê este arquivo | `cargo test the_events_file` |
| Correções para o ciclo de melhoria | `.coucou/registro.jsonl`, `evals/colher.py`, `evals/LICOES.md` | O que o Coucou mandou e o que você corrigiu nos 30 min seguintes | `python evals/colher.py` |

## Versões

Cada versão adiciona uma linha em `windows/VERSOES-BR.md`, o nome em `windows/versao-br.json`, o número em `package.json`, `src-tauri/tauri.conf.json` e `Cargo.toml`, a entrada em `windows/src/whats-new/whats-new.json` e a tag `br-v<número>`.
