//! CM Suporte: configuração fixa deste fork.
//!
//! Tudo o que diferencia o CM Suporte do RustDesk em tempo de execução fica aqui, aplicado em
//! [`aplicar`], que roda no início de cada processo (via `load_custom_client`/`read_custom_client`).
//! Usa os mapas de configuração forçada do hbb_common (o mesmo mecanismo do "custom client" do
//! upstream), sem modificar `libs/hbb_common`. O usuário não consegue alterar esses valores: o
//! hbb_common lê primeiro `OVERWRITE_SETTINGS` e recusa gravar opções presentes nele.

use base::config::keys;
use hbb_common::{
    config::{self, Config},
    log,
    sodiumoxide::base64,
};

/// Nome do aplicativo. Define também as pastas (%APPDATA%\CM Suporte) e o nome do pipe de IPC,
/// separando o CM Suporte de um RustDesk instalado na mesma máquina.
pub const APP_NAME: &str = "CM Suporte";

/// Servidor de ID (hbbs) e relay (hbbr) próprio, na VM Oracle da CODTEC.
pub const SERVIDOR: &str = "rds.codtec.com.br";

/// Chave pública do servidor (id_ed25519.pub do hbbs). Sem ela a conexão é recusada.
pub const CHAVE_SERVIDOR: &str = "3+4E6xGOxKMPr0fdVjQhvc5e4hc4zEkO78gAIJ2glSY=";

/// Variável de ambiente com a senha da sessão, definida pelo Circuit Manager ao iniciar
/// `cm-suporte.exe --server`. Lida uma vez e removida do ambiente do processo.
pub const ENV_SENHA_SESSAO: &str = "CMS_SENHA_SESSAO";

/// Argumentos aceitos. Qualquer outro (inclusive nenhum, que abriria a interface do RustDesk)
/// encerra o processo sem abrir janela. `--check-hwcodec-config` é um subprocesso interno do
/// servidor para testar o codec de hardware.
pub const ARGUMENTOS_PERMITIDOS: &[&str] = &[
    "--server",
    "--get-id",
    "--version",
    "--build-date",
    "--check-hwcodec-config",
];

/// A sessão de transferência de arquivos do RustDesk (gerenciador de arquivos) é recusada:
/// arquivos só passam por copiar e colar, aprovados pelo usuário (src/cm_arquivos.rs).
pub const SEM_SESSAO_DE_ARQUIVOS: bool = true;

/// Opções do servidor (lado controlado), forçadas em `OVERWRITE_SETTINGS`.
const OPCOES: &[(&str, &str)] = &[
    // Servidor próprio. Nenhum servidor público da RustDesk é usado.
    ("custom-rendezvous-server", SERVIDOR),
    (keys::OPTION_RELAY_SERVER, SERVIDOR),
    ("key", CHAVE_SERVIDOR),
    ("api-server", ""),
    // Só a senha da sessão (permanente em memória, ver aplicar_senha_sessao); sem senha
    // temporária e sem aprovação por clique.
    (keys::OPTION_VERIFICATION_METHOD, "use-permanent-password"),
    (keys::OPTION_APPROVE_MODE, "password"),
    // Com aprovação só por senha, o upstream permite esconder o gerenciador de conexões.
    ("allow-hide-cm", "Y"),
    // Permissões: "custom" faz valer cada enable-* abaixo.
    (keys::OPTION_ACCESS_MODE, "custom"),
    (keys::OPTION_ENABLE_KEYBOARD, "Y"),
    (keys::OPTION_ENABLE_CLIPBOARD, "Y"),
    // Arquivos só por copiar e colar, cada lista aprovada pelo usuário (src/cm_arquivos.rs).
    // A sessão de transferência de arquivos (gerenciador de arquivos) é recusada na conexão.
    (keys::OPTION_ENABLE_FILE_TRANSFER, "Y"),
    (keys::OPTION_ENABLE_FILE_COPY_PASTE, "Y"),
    (keys::OPTION_ENABLE_AUDIO, "N"),
    (keys::OPTION_ENABLE_CAMERA, "N"),
    (keys::OPTION_ENABLE_TERMINAL, "N"),
    (keys::OPTION_ENABLE_REMOTE_PRINTER, "N"),
    (keys::OPTION_ENABLE_REMOTE_RESTART, "N"),
    (keys::OPTION_ENABLE_TUNNEL, "N"),
    (keys::OPTION_ENABLE_RECORD_SESSION, "N"),
    (keys::OPTION_ALLOW_AUTO_RECORD_INCOMING, "N"),
    (keys::OPTION_ENABLE_BLOCK_INPUT, "N"),
    (keys::OPTION_ENABLE_PRIVACY_MODE, "N"),
    (keys::OPTION_ALLOW_REMOTE_CONFIG_MODIFICATION, "N"),
    (keys::OPTION_ALLOW_REMOTE_CM_MODIFICATION, "N"),
    (keys::OPTION_ENABLE_TRUSTED_DEVICES, "N"),
    // Sem descoberta na rede local, sem acesso direto por IP e sem atualização.
    (keys::OPTION_ENABLE_LAN_DISCOVERY, "N"),
    ("direct-server", "N"),
    (keys::OPTION_ENABLE_CHECK_UPDATE, "N"),
    (keys::OPTION_ALLOW_AUTO_UPDATE, "N"),
];

/// Opções locais forçadas em `OVERWRITE_LOCAL_SETTINGS`.
const OPCOES_LOCAIS: &[(&str, &str)] = &[(keys::OPTION_ENABLE_CHECK_UPDATE, "N")];

/// Opções "embutidas" (`BUILTIN_SETTINGS`).
const OPCOES_EMBUTIDAS: &[(&str, &str)] = &[
    // Sem cadastro do dispositivo em API (nenhum heartbeat HTTP).
    (keys::OPTION_REGISTER_DEVICE, "N"),
    (keys::OPTION_HIDE_TRAY, "Y"),
    (keys::OPTION_DISABLE_CHANGE_PERMANENT_PASSWORD, "Y"),
    (keys::OPTION_DISABLE_CHANGE_ID, "Y"),
    (keys::OPTION_ALLOW_DEEP_LINK_PASSWORD, "N"),
    (keys::OPTION_ALLOW_DEEP_LINK_SERVER_SETTINGS, "N"),
    (keys::OPTION_ALLOW_LOGON_SCREEN_PASSWORD, "N"),
];

/// Opções "rígidas" (`HARD_SETTINGS`).
const OPCOES_RIGIDAS: &[(&str, &str)] = &[
    ("conn-type", "incoming"),
    ("disable-installation", "Y"),
    ("disable-settings", "Y"),
    ("disable-account", "Y"),
    ("disable-ab", "Y"),
];

/// Aplica a configuração do CM Suporte. Idempotente; deve rodar antes de qualquer acesso a `Config`.
pub fn aplicar() {
    *config::APP_NAME.write().unwrap() = APP_NAME.to_owned();
    *config::EXE_RENDEZVOUS_SERVER.write().unwrap() = String::new();
    inserir(&config::OVERWRITE_SETTINGS, OPCOES);
    inserir(&config::OVERWRITE_LOCAL_SETTINGS, OPCOES_LOCAIS);
    inserir(&config::BUILTIN_SETTINGS, OPCOES_EMBUTIDAS);
    inserir(&config::HARD_SETTINGS, OPCOES_RIGIDAS);
    if crate::is_server() {
        // `aplicar` roda mais de uma vez por processo; a variável só existe na primeira.
        static SENHA: std::sync::Once = std::sync::Once::new();
        SENHA.call_once(|| {
            aplicar_senha_sessao();
            #[cfg(windows)]
            crate::cm_arquivos::ler_canal_do_ambiente();
        });
    }
}

fn inserir(
    mapa: &std::sync::RwLock<std::collections::HashMap<String, String>>,
    opcoes: &[(&str, &str)],
) {
    let mut mapa = mapa.write().unwrap();
    for (k, v) in opcoes {
        mapa.insert((*k).to_owned(), (*v).to_owned());
    }
}

/// Senha da sessão, só em memória.
///
/// Lê `CMS_SENHA_SESSAO`, remove a variável do ambiente (não chega a processos filhos) e guarda
/// apenas o hash SHA-256(senha + sal aleatório) em `HARD_SETTINGS` ("password"/"salt"), o mesmo
/// formato de senha predefinida que o hbb_common já entende. Nada é gravado em disco: os mapas
/// de configuração forçada nunca são salvos, e a senha permanente local (arquivo .toml) é apagada.
/// O desafio de login (sal + hash) segue o upstream, então o visualizador web e o app oficial
/// conectam com essa senha. Sem a variável, não há senha válida e toda conexão é recusada.
fn aplicar_senha_sessao() {
    let senha = std::env::var(ENV_SENHA_SESSAO).unwrap_or_default();
    std::env::remove_var(ENV_SENHA_SESSAO);

    // Uma senha permanente local teria prioridade sobre a predefinida; não deve existir.
    let (local, _) = Config::get_local_permanent_password_storage_and_salt();
    if !local.is_empty() {
        let mut opcoes = config::BUILTIN_SETTINGS.write().unwrap();
        let anterior = opcoes.remove(keys::OPTION_DISABLE_CHANGE_PERMANENT_PASSWORD);
        drop(opcoes);
        Config::set_permanent_password("");
        if let Some(v) = anterior {
            config::BUILTIN_SETTINGS
                .write()
                .unwrap()
                .insert(keys::OPTION_DISABLE_CHANGE_PERMANENT_PASSWORD.to_owned(), v);
        }
    }

    let mut rigidas = config::HARD_SETTINGS.write().unwrap();
    rigidas.remove("password");
    rigidas.remove("salt");
    if senha.is_empty() {
        log::warn!("{ENV_SENHA_SESSAO} ausente: conexões de entrada serão recusadas");
        return;
    }
    let sal = Config::get_auto_password(32);
    let h1 = config::compute_permanent_password_h1(&senha, &sal);
    drop(senha);
    let armazenado = "00".to_owned() + &base64::encode(h1, base64::Variant::Original);
    rigidas.insert("password".to_owned(), armazenado);
    rigidas.insert("salt".to_owned(), sal);
    log::info!("senha da sessão definida (somente em memória)");
}

/// `true` quando o primeiro argumento é um dos aceitos pelo CM Suporte.
pub fn argumento_permitido(args: &[String]) -> bool {
    args.first()
        .map_or(false, |a| ARGUMENTOS_PERMITIDOS.contains(&a.as_str()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn argumentos() {
        assert!(argumento_permitido(&["--server".to_owned()]));
        assert!(argumento_permitido(&["--get-id".to_owned()]));
        assert!(!argumento_permitido(&[]));
        assert!(!argumento_permitido(&["--cm".to_owned()]));
        assert!(!argumento_permitido(&["--tray".to_owned()]));
        assert!(!argumento_permitido(&["rustdesk://abc".to_owned()]));
    }
}
