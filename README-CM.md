# CM Suporte

Componente de acesso remoto do [Circuit Manager](https://github.com/CODTEC-SISTEMAS/CircuitManager).
O Circuit Manager inicia o `cm-suporte.exe` quando o usuário pede ajuda, e um voluntário vê e controla a
tela pelo visualizador web do CircuitManager Support. O componente não mostra janelas próprias: quem
conversa com o usuário é o Circuit Manager.

## Origem e licença

Este repositório é um fork do [RustDesk](https://github.com/rustdesk/rustdesk), a partir da tag
[1.5.3](https://github.com/rustdesk/rustdesk/tree/1.5.3), e segue a mesma licença,
[AGPL-3.0](LICENCE). O código-fonte de cada binário publicado é a tag `cm-v*` correspondente.
O protocolo de rede não foi alterado.

`libs/hbb_common` (submódulo) não é modificado. As personalizações ficam em `src/`.

## Mudanças em relação ao RustDesk 1.5.3

| Tarefa | Mudança |
| --- | --- |
| Base | Ícone próprio (`res/cm`); CI só para Windows x64 (`.github/workflows/cm-build.yml`); demais workflows desativados (`*.yml.disabled`) |
| Identidade | Nome "CM Suporte" (pastas em `%APPDATA%\CM Suporte`, pipe de IPC próprio); executável `cm-suporte.exe`, extraído em `%LOCALAPPDATA%\cm-suporte`; VERSIONINFO da CODTEC SISTEMAS (`flutter/windows/runner/Runner.rc`, `libs/portable/Cargo.toml`); ícone em `res/icon.ico` e `app_icon.ico` |
| Configuração fixa | Tudo em [`src/cm.rs`](src/cm.rs), aplicado por `load_custom_client`/`read_custom_client` em todo processo. `custom.txt` e configuração pelo nome do executável são ignorados |
| Servidor | `rds.codtec.com.br` (ID e relay) com a chave pública da CODTEC; sem API (`register-device = N`) |
| Sem janelas | Só `--server`, `--get-id`, `--version`, `--build-date` e `--check-hwcodec-config` rodam; o resto (interface, `--tray`, `--cm`, quadro branco, instalação, links `rustdesk://`) encerra sem abrir nada. O servidor não inicia o gerenciador de conexões nem a bandeja |
| Senha da sessão | Lida de `CMS_SENHA_SESSAO` e removida do ambiente; só o hash (SHA-256 com sal aleatório) fica em memória. Sem a variável, toda conexão é recusada |
| Arquivos | Só por copiar e colar ([`src/cm_arquivos.rs`](src/cm_arquivos.rs)): a área de transferência de arquivos, que no upstream roda no `--cm`, roda no próprio servidor. Antes de qualquer arquivo passar, nos dois sentidos, o usuário escolhe no Circuit Manager quais permitir (pipe local `CMS_CANAL`); só a lista aprovada segue, e pedidos de conteúdo fora dela são recusados. Pastas não são aceitas. Sem o canal, nada passa. A sessão de transferência de arquivos (gerenciador de arquivos) é recusada. Espera do Windows pela resposta: 120 s (`libs/clipboard`, upstream 30 s) |
| Recursos | Ligados: tela, mouse, teclado, texto e arquivos (copiar e colar) da área de transferência. Desligados: sessão de transferência de arquivos, áudio, câmera, terminal, impressora, reinício, túnel/RDP, gravação, bloqueio de entrada, modo privacidade, descoberta na LAN, acesso direto por IP, atualização |

### Opções forçadas

| Opção | Valor | Mapa |
| --- | --- | --- |
| `custom-rendezvous-server`, `relay-server` | `rds.codtec.com.br` | OVERWRITE_SETTINGS |
| `key` | chave pública do hbbs | OVERWRITE_SETTINGS |
| `verification-method` | `use-permanent-password` | OVERWRITE_SETTINGS |
| `approve-mode` | `password` | OVERWRITE_SETTINGS |
| `allow-hide-cm` | `Y` | OVERWRITE_SETTINGS |
| `access-mode` | `custom` | OVERWRITE_SETTINGS |
| `enable-keyboard`, `enable-clipboard`, `enable-file-transfer`, `enable-file-copy-paste` | `Y` | OVERWRITE_SETTINGS |
| `enable-audio`, `enable-camera`, `enable-terminal`, `enable-remote-printer`, `enable-remote-restart`, `enable-tunnel`, `enable-record-session`, `allow-auto-record-incoming`, `enable-block-input`, `enable-privacy-mode`, `allow-remote-config-modification`, `allow-remote-cm-modification`, `enable-trusted-devices` | `N` | OVERWRITE_SETTINGS |
| `enable-lan-discovery`, `direct-server`, `enable-check-update`, `allow-auto-update` | `N` | OVERWRITE_SETTINGS (e LOCAL para `enable-check-update`) |
| `register-device` | `N` | BUILTIN_SETTINGS |
| `hide-tray`, `disable-change-permanent-password`, `disable-change-id` | `Y` | BUILTIN_SETTINGS |
| `allow-deep-link-password`, `allow-deep-link-server-settings`, `allow-logon-screen-password` | `N` | BUILTIN_SETTINGS |
| `conn-type` | `incoming` | HARD_SETTINGS |
| `disable-installation`, `disable-settings`, `disable-account`, `disable-ab` | `Y` | HARD_SETTINGS |
| `password`, `salt` | hash da senha da sessão | HARD_SETTINGS (só com `--server`) |

### O que sobra de servidores públicos

`RENDEZVOUS_SERVERS`/`RS_PUB_KEY` continuam definidos em `libs/hbb_common` (não modificado), mas só são
usados quando não há servidor configurado, o que nunca acontece aqui. A busca de atualização não roda
em cliente personalizado e está desligada. O motor Flutter e os pacotes vcpkg são baixados apenas na CI.

## Como gerar uma release

1. Na branch `cm/1.5.3`, crie e envie a tag `cm-v<versão do RustDesk>-<revisão>`, por exemplo
   `git tag cm-v1.5.3-1 && git push origin cm-v1.5.3-1`.
2. O workflow **CM Suporte - build Windows x64** compila o portátil e publica na GitHub Release:
   - `cm-suporte-<versão>-x64.exe`
   - `cm-suporte-<versão>-x64.exe.sha256`
3. Pela aba Actions, `workflow_dispatch` compila sem publicar (só artifact).

### Assinatura (opcional)

Com o segredo `SIGNPATH_API_TOKEN` e as variáveis `SIGNPATH_ORGANIZATION_ID`, `SIGNPATH_PROJECT_SLUG`,
`SIGNPATH_POLICY_SLUG` e `SIGNPATH_ARTIFACT_CONFIG_SLUG`, o executável é assinado pela
[SignPath Foundation](https://signpath.org/) (gratuito para código aberto) antes da release.
Sem o segredo, a etapa é pulada e a release sai sem assinatura.

## Atualizar a base do RustDesk

Crie uma branch `cm/<nova versão>` a partir da tag do upstream e reaplique os commits `cm:` desta branch.
