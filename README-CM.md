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

As próximas mudanças (identidade, servidor embutido, sem janelas, senha por sessão, recursos desligados)
serão listadas aqui conforme forem feitas.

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
