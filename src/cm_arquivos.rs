//! CM Suporte: copiar e colar arquivos (Windows), com aprovação do usuário no Circuit Manager.
//!
//! No upstream, a área de transferência de arquivos (protocolo "cliprdr") do lado controlado roda no
//! gerenciador de conexões (`--cm`). O CM Suporte não abre esse processo, então ela roda aqui, numa
//! tarefa por conexão que ocupa o lugar dele: recebe o que a conexão mandaria ao `--cm` e devolve o
//! que o `--cm` mandaria à conexão.
//!
//! Antes de qualquer arquivo passar, nos dois sentidos, a lista é mostrada ao usuário pelo Circuit
//! Manager (canal local `CMS_CANAL`), que escolhe quais arquivos permitir. Só a lista aprovada segue
//! adiante, e pedidos de conteúdo de arquivos fora dela são recusados. Pastas não são aceitas.
//! Sem o canal (ou sem resposta), nada passa.

use crate::ipc::Data;
use clipboard::{ClipboardFile, ContextSend};
use hbb_common::{
    lazy_static, log,
    serde_json::{self, json},
    tokio::{self, sync::mpsc},
};
use std::{
    collections::HashSet,
    fs::File,
    io::{BufRead, BufReader, Write},
    sync::{atomic::AtomicU64, atomic::Ordering, Mutex, OnceLock},
};

/// Variável de ambiente com o nome do pipe criado pelo Circuit Manager para as aprovações.
pub const ENV_CANAL: &str = "CMS_CANAL";

const NOME_DESCRITOR: &str = "FileGroupDescriptorW";
const CB_RESPONSE_OK: i32 = 1;
const CB_RESPONSE_FAIL: i32 = 2;
/// Tamanho de um FILEDESCRIPTORW / CLIPRDR_FILEDESCRIPTOR (MS-RDPECLIP 2.2.5.2.3.1).
const TAM_ITEM: usize = 592;
const POS_ATRIBUTOS: usize = 36;
const POS_TAMANHO_ALTO: usize = 64;
const POS_TAMANHO_BAIXO: usize = 68;
const POS_NOME: usize = 72;
const FD_ATTRIBUTES: u32 = 0x04;
const FILE_ATTRIBUTE_DIRECTORY: u32 = 0x10;

static CANAL_NOME: OnceLock<String> = OnceLock::new();

lazy_static::lazy_static! {
    static ref CANAL: Mutex<Option<(BufReader<File>, File)>> = Default::default();
}
static PEDIDOS: AtomicU64 = AtomicU64::new(0);

/// Lê e remove do ambiente o nome do canal. Chamado uma vez, no início do `--server`.
pub fn ler_canal_do_ambiente() {
    let nome = std::env::var(ENV_CANAL).unwrap_or_default();
    std::env::remove_var(ENV_CANAL);
    if nome.starts_with(r"\\.\pipe\") {
        CANAL_NOME.set(nome).ok();
    } else if !nome.is_empty() {
        log::warn!("{ENV_CANAL} inválido; arquivos serão recusados");
    }
}

/// Ocupa o lugar do gerenciador de conexões para uma conexão: `rx` recebe o que iria ao `--cm`;
/// `tx` entrega à conexão o que viria dele.
pub async fn atender(mut rx: mpsc::UnboundedReceiver<Data>, tx: mpsc::UnboundedSender<Data>) {
    // A conexão manda Login (com o id) quando a senha confere.
    let (conn_id, mut habilitado) = loop {
        match rx.recv().await {
            Some(Data::Login {
                id,
                authorized: true,
                file_transfer_enabled,
                is_file_transfer: false,
                ..
            }) => break (id, file_transfer_enabled),
            Some(_) => continue,
            None => return,
        }
    };
    if let Err(e) = ContextSend::make_sure_enabled() {
        log::error!("área de transferência de arquivos indisponível: {e}");
        while rx.recv().await.is_some() {}
        return;
    }
    let rx_clip = clipboard::get_rx_cliprdr_server(conn_id);
    let mut rx_clip = rx_clip.lock().await;
    tx.send(Data::ClipboardFile(ClipboardFile::MonitorReady)).ok();

    let mut portao = Portao::default();
    loop {
        tokio::select! {
            dado = rx.recv() => match dado {
                Some(Data::ClipboardFile(clip)) => {
                    if !habilitado && !clip.is_beginning_message() {
                        continue;
                    }
                    for d in portao.do_peer(clip).await {
                        d.entregar(conn_id, &tx);
                    }
                }
                Some(Data::ClipboardFileEnabled(b)) => habilitado = b,
                Some(Data::Close) | None => break,
                Some(_) => {}
            },
            clip = rx_clip.recv() => match clip {
                Some(clip) => {
                    if !habilitado {
                        continue;
                    }
                    for d in portao.do_host(clip).await {
                        d.entregar(conn_id, &tx);
                    }
                }
                None => break,
            },
        }
    }
    drop(rx_clip);
    clipboard::remove_channel_by_conn_id(conn_id);
    crate::clipboard::try_empty_clipboard_files(crate::clipboard::ClipboardSide::Host, conn_id);
}

/// Para onde vai uma mensagem: ao cliprdr deste computador ou ao voluntário (pela conexão).
enum Destino {
    Host(ClipboardFile),
    Peer(ClipboardFile),
}

impl Destino {
    fn entregar(self, conn_id: i32, tx: &mpsc::UnboundedSender<Data>) {
        match self {
            Destino::Host(clip) => {
                let _ = ContextSend::proc(|c| c.server_clip_file(conn_id, clip).map_err(|e| e.into()));
            }
            Destino::Peer(clip) => {
                tx.send(Data::ClipboardFile(clip)).ok();
            }
        }
    }
}

#[derive(Default)]
struct Portao {
    /// Ids do formato de lista de arquivos anunciados por cada lado.
    formato_peer: HashSet<i32>,
    formato_host: HashSet<i32>,
    /// Último formato pedido a cada lado (o protocolo atende um pedido por vez).
    pedido_ao_peer: Option<i32>,
    pedido_ao_host: Option<i32>,
    /// Índice na lista aprovada -> índice na lista original.
    mapa_receber: Vec<i32>,
    mapa_enviar: Vec<i32>,
}

impl Portao {
    /// Mensagem vinda do voluntário.
    async fn do_peer(&mut self, clip: ClipboardFile) -> Vec<Destino> {
        match clip {
            ClipboardFile::FormatList { ref format_list } => {
                self.formato_peer = ids_lista_arquivos(format_list);
                self.mapa_receber.clear();
                vec![Destino::Host(clip)]
            }
            ClipboardFile::FormatDataRequest { requested_format_id } => {
                self.pedido_ao_host = Some(requested_format_id);
                vec![Destino::Host(clip)]
            }
            ClipboardFile::FormatDataResponse { msg_flags, format_data } => {
                let lista = self
                    .pedido_ao_peer
                    .take()
                    .map_or(false, |id| self.formato_peer.contains(&id));
                if !lista || msg_flags != CB_RESPONSE_OK {
                    return vec![Destino::Host(ClipboardFile::FormatDataResponse { msg_flags, format_data })];
                }
                // Arquivos do voluntário que o usuário está colando aqui.
                let resposta = match aprovar("receber", &format_data).await {
                    Some((dados, mapa)) => {
                        self.mapa_receber = mapa;
                        ClipboardFile::FormatDataResponse { msg_flags: CB_RESPONSE_OK, format_data: dados }
                    }
                    None => {
                        self.mapa_receber.clear();
                        falha_dados()
                    }
                };
                vec![Destino::Host(resposta)]
            }
            ClipboardFile::FileContentsRequest {
                stream_id,
                list_index,
                dw_flags,
                n_position_low,
                n_position_high,
                cb_requested,
                have_clip_data_id,
                clip_data_id,
            } => match self.mapa_enviar.get(list_index as usize) {
                Some(&original) if list_index >= 0 => vec![Destino::Host(ClipboardFile::FileContentsRequest {
                    stream_id,
                    list_index: original,
                    dw_flags,
                    n_position_low,
                    n_position_high,
                    cb_requested,
                    have_clip_data_id,
                    clip_data_id,
                })],
                // Arquivo deste computador que o usuário não aprovou.
                _ => vec![Destino::Peer(falha_conteudo(stream_id))],
            },
            outro => vec![Destino::Host(outro)],
        }
    }

    /// Mensagem vinda do cliprdr deste computador.
    async fn do_host(&mut self, clip: ClipboardFile) -> Vec<Destino> {
        match clip {
            ClipboardFile::FormatList { ref format_list } => {
                self.formato_host = ids_lista_arquivos(format_list);
                self.mapa_enviar.clear();
                vec![Destino::Peer(clip)]
            }
            ClipboardFile::FormatDataRequest { requested_format_id } => {
                self.pedido_ao_peer = Some(requested_format_id);
                vec![Destino::Peer(clip)]
            }
            ClipboardFile::FormatDataResponse { msg_flags, format_data } => {
                let lista = self
                    .pedido_ao_host
                    .take()
                    .map_or(false, |id| self.formato_host.contains(&id));
                if !lista || msg_flags != CB_RESPONSE_OK {
                    return vec![Destino::Peer(ClipboardFile::FormatDataResponse { msg_flags, format_data })];
                }
                // Arquivos deste computador que o voluntário está colando do lado dele.
                let resposta = match aprovar("enviar", &format_data).await {
                    Some((dados, mapa)) => {
                        self.mapa_enviar = mapa;
                        ClipboardFile::FormatDataResponse { msg_flags: CB_RESPONSE_OK, format_data: dados }
                    }
                    None => {
                        self.mapa_enviar.clear();
                        falha_dados()
                    }
                };
                vec![Destino::Peer(resposta)]
            }
            ClipboardFile::FileContentsRequest {
                stream_id,
                list_index,
                dw_flags,
                n_position_low,
                n_position_high,
                cb_requested,
                have_clip_data_id,
                clip_data_id,
            } => match self.mapa_receber.get(list_index as usize) {
                Some(&original) if list_index >= 0 => vec![Destino::Peer(ClipboardFile::FileContentsRequest {
                    stream_id,
                    list_index: original,
                    dw_flags,
                    n_position_low,
                    n_position_high,
                    cb_requested,
                    have_clip_data_id,
                    clip_data_id,
                })],
                _ => vec![Destino::Host(falha_conteudo(stream_id))],
            },
            // Arquivos para o registro de auditoria do upstream: não saem daqui.
            ClipboardFile::Files { .. } => vec![],
            outro => vec![Destino::Peer(outro)],
        }
    }
}

fn ids_lista_arquivos(lista: &[(i32, String)]) -> HashSet<i32> {
    lista
        .iter()
        .filter(|(_, nome)| nome.eq_ignore_ascii_case(NOME_DESCRITOR))
        .map(|(id, _)| *id)
        .collect()
}

fn falha_dados() -> ClipboardFile {
    ClipboardFile::FormatDataResponse { msg_flags: CB_RESPONSE_FAIL, format_data: vec![] }
}

fn falha_conteudo(stream_id: i32) -> ClipboardFile {
    ClipboardFile::FileContentsResponse { msg_flags: CB_RESPONSE_FAIL, stream_id, requested_data: vec![] }
}

struct Item<'a> {
    nome: String,
    tamanho: u64,
    pasta: bool,
    bytes: &'a [u8],
}

/// Lista de arquivos: u32 com a quantidade, seguido de um descritor de 592 bytes por arquivo.
fn ler_lista(dados: &[u8]) -> Option<Vec<Item<'_>>> {
    let n = u32::from_le_bytes(dados.get(0..4)?.try_into().ok()?) as usize;
    if n == 0 || dados.len() < 4 + n * TAM_ITEM {
        return None;
    }
    let u32_em = |b: &[u8], p: usize| u32::from_le_bytes(b[p..p + 4].try_into().unwrap());
    let mut itens = Vec::with_capacity(n);
    for i in 0..n {
        let b = &dados[4 + i * TAM_ITEM..4 + (i + 1) * TAM_ITEM];
        let flags = u32_em(b, 0);
        let atributos = u32_em(b, POS_ATRIBUTOS);
        let tamanho = ((u32_em(b, POS_TAMANHO_ALTO) as u64) << 32) | u32_em(b, POS_TAMANHO_BAIXO) as u64;
        let unidades: Vec<u16> = b[POS_NOME..TAM_ITEM]
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .take_while(|&u| u != 0)
            .collect();
        let nome = String::from_utf16_lossy(&unidades);
        let pasta = (flags & FD_ATTRIBUTES != 0 && atributos & FILE_ATTRIBUTE_DIRECTORY != 0)
            || nome.contains('\\')
            || nome.contains('/');
        itens.push(Item { nome, tamanho, pasta, bytes: b });
    }
    Some(itens)
}

/// Pergunta ao usuário quais arquivos podem passar. Devolve a lista reduzida aos aprovados e o mapa
/// de índices, ou `None` se nenhum foi aprovado.
async fn aprovar(direcao: &'static str, dados: &[u8]) -> Option<(Vec<u8>, Vec<i32>)> {
    let itens = ler_lista(dados)?;
    let arquivos: Vec<usize> = (0..itens.len()).filter(|&i| !itens[i].pasta).collect();
    let pastas = itens.iter().filter(|i| i.pasta && !i.nome.contains('\\') && !i.nome.contains('/')).count();
    let pedido = json!({
        "tipo": "arquivos",
        "direcao": direcao,
        "arquivos": arquivos.iter().map(|&i| json!({ "nome": itens[i].nome, "tamanho": itens[i].tamanho })).collect::<Vec<_>>(),
        "pastas": pastas,
    });
    log::info!("arquivos para aprovar ({direcao}): {} arquivo(s), {pastas} pasta(s)", arquivos.len());
    if arquivos.is_empty() {
        perguntar(pedido).await; // só para o Circuit Manager avisar que pastas não são aceitas
        return None;
    }
    let permitidos = perguntar(pedido).await?;
    let mut escolhidos: Vec<usize> = permitidos.into_iter().filter_map(|p| arquivos.get(p).copied()).collect();
    escolhidos.sort_unstable();
    escolhidos.dedup();
    log::info!("arquivos aprovados ({direcao}): {}", escolhidos.len());
    if escolhidos.is_empty() {
        return None;
    }
    let mut saida = Vec::with_capacity(4 + escolhidos.len() * TAM_ITEM);
    saida.extend_from_slice(&(escolhidos.len() as u32).to_le_bytes());
    for &i in &escolhidos {
        saida.extend_from_slice(itens[i].bytes);
    }
    Some((saida, escolhidos.into_iter().map(|i| i as i32).collect()))
}

/// Envia o pedido ao Circuit Manager e espera a resposta `{"id":…, "permitidos":[índices]}`.
async fn perguntar(mut pedido: serde_json::Value) -> Option<Vec<usize>> {
    let id = PEDIDOS.fetch_add(1, Ordering::Relaxed) + 1;
    pedido["id"] = json!(id);
    tokio::task::spawn_blocking(move || perguntar_sync(id, pedido)).await.ok().flatten()
}

fn perguntar_sync(id: u64, pedido: serde_json::Value) -> Option<Vec<usize>> {
    let nome = CANAL_NOME.get()?;
    let mut canal = CANAL.lock().unwrap();
    if canal.is_none() {
        let arquivo = std::fs::OpenOptions::new().read(true).write(true).open(nome).ok()?;
        let escrita = arquivo.try_clone().ok()?;
        *canal = Some((BufReader::new(arquivo), escrita));
    }
    let (leitura, escrita) = canal.as_mut()?;
    let resultado = (|| -> std::io::Result<Option<Vec<usize>>> {
        writeln!(escrita, "{pedido}")?;
        escrita.flush()?;
        loop {
            let mut linha = String::new();
            if leitura.read_line(&mut linha)? == 0 {
                return Err(std::io::ErrorKind::UnexpectedEof.into());
            }
            let Ok(r) = serde_json::from_str::<serde_json::Value>(&linha) else { continue };
            if r["id"].as_u64() != Some(id) {
                continue;
            }
            return Ok(r["permitidos"]
                .as_array()
                .map(|a| a.iter().filter_map(|v| v.as_u64().map(|v| v as usize)).collect()));
        }
    })();
    match resultado {
        Ok(r) => r,
        Err(e) => {
            log::warn!("canal com o Circuit Manager: {e}");
            *canal = None;
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(nome: &str, tamanho: u64, pasta: bool) -> Vec<u8> {
        let mut b = vec![0u8; TAM_ITEM];
        b[0..4].copy_from_slice(&(FD_ATTRIBUTES | 0x40).to_le_bytes());
        if pasta {
            b[POS_ATRIBUTOS..POS_ATRIBUTOS + 4].copy_from_slice(&FILE_ATTRIBUTE_DIRECTORY.to_le_bytes());
        }
        b[POS_TAMANHO_ALTO..POS_TAMANHO_ALTO + 4].copy_from_slice(&((tamanho >> 32) as u32).to_le_bytes());
        b[POS_TAMANHO_BAIXO..POS_TAMANHO_BAIXO + 4].copy_from_slice(&(tamanho as u32).to_le_bytes());
        for (i, u) in nome.encode_utf16().enumerate() {
            b[POS_NOME + i * 2..POS_NOME + i * 2 + 2].copy_from_slice(&u.to_le_bytes());
        }
        b
    }

    #[test]
    fn le_lista() {
        let mut d = 3u32.to_le_bytes().to_vec();
        d.extend(item("nota.pdf", 5_000_000_000, false));
        d.extend(item("fotos", 0, true));
        d.extend(item("fotos\\a.jpg", 10, false));
        let l = ler_lista(&d).unwrap();
        assert_eq!(l.len(), 3);
        assert_eq!(l[0].nome, "nota.pdf");
        assert_eq!(l[0].tamanho, 5_000_000_000);
        assert!(!l[0].pasta && l[1].pasta && l[2].pasta);
        assert!(ler_lista(&d[..100]).is_none());
    }
}
