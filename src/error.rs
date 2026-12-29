// SPDX-FileCopyrightText: 2026 Gabriel Vieira Soriano Aderaldo
// SPDX-License-Identifier: AGPL-3.0-or-later

// Tudo que pode dar errado no sbox, cada caso com o seu nome — como um
// `enum SboxError: Error` da Swift. A mensagem que o usuário vê fica no
// `Display`, num lugar só.

use std::fmt;
use std::io;

pub type Result<Value> = std::result::Result<Value, SboxError>;

pub enum SboxError {
    // Linha de comando
    UnknownCommand(String),
    UnknownOption { command: &'static str, option: String },
    WrongArgumentCount { command: &'static str },
    MissingOptionValue { option: String },
    InvalidClearDelay,
    MissingCommandToRun,

    // Cofre e buckets
    VaultLocationUnknown,
    NotAVault { directory: String },
    InvalidBucketName(String),
    MissingEncSuffix(String),
    BucketNotFound { bucket: String },
    BucketAlreadyExists { bucket: String },
    BucketIsPlaintext { bucket: String },

    // Chave no Proton Pass
    InvalidSettings { line: usize },
    InvalidProtonPassReference(String),
    ProtonPassNotInstalled,
    ProtonPassLoggedOut,
    ProtonPassUnreachable,
    ProtonPassItemNotFound { reference: String },
    ProtonPassFailed { status: i32, standard_error: String },
    BucketDoesNotOpen { bucket: String, reason: Box<SboxError> },
    DoctorFoundProblems { count: usize },

    // Secrets
    InvalidKey,
    SecretNotFound { key: String, bucket: String },
    InvalidEnvironmentName { key: String },
    EmptyValue,
    ValuesDoNotMatch,
    Cancelled,
    NoTerminal,
    EmptyStandardInput,
    DialogWithValue,
    NoDialog,

    // sops
    SopsFailed { subcommand: String, status: i32, standard_error: String },
    SopsReturnedPlaintext,
    InvalidJSON { reason: &'static str, offset: usize },
    NestedValuesUnsupported,

    // Sistema
    LaunchFailed { program: String, reason: io::Error },
    ClipboardFailed { tool: &'static str, status: i32 },
    PasteboardFailed,
    DialogFailed { tool: &'static str, status: i32, standard_error: String },
    FileAlreadyExists { path: String },
    FileOperationFailed { action: &'static str, path: String, reason: io::Error },
}

impl fmt::Display for SboxError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        use SboxError::*;
        match self {
            UnknownCommand(command) => write!(formatter, "comando desconhecido: {command} — veja `sbox --help`"),
            UnknownOption { command, option } => write!(formatter, "{command}: opção desconhecida {option}"),
            WrongArgumentCount { command } => write!(formatter, "{command}: argumentos errados — veja `sbox --help`"),
            MissingOptionValue { option } => write!(formatter, "{option} precisa de um valor"),
            InvalidClearDelay => write!(formatter, "--clear espera segundos (ex.: 30)"),
            MissingCommandToRun => write!(formatter, "run: faltou o comando — sbox run <bucket> -- <cmd...>"),

            VaultLocationUnknown => write!(formatter, "não sei onde fica o cofre: use --dir ou SOPS_BOX_DIR"),
            NotAVault { directory } => write!(formatter, "{directory} não parece um cofre sops (falta o .sops.yaml)"),
            InvalidBucketName(name) => write!(formatter, "nome de bucket inválido: '{name}'"),
            MissingEncSuffix(name) => {
                write!(formatter, "'{name}': todo bucket precisa terminar em .enc.yaml (ou passe só o nome)")
            }
            BucketNotFound { bucket } => write!(formatter, "bucket '{bucket}' não existe — veja `sbox ls`"),
            BucketAlreadyExists { bucket } => write!(formatter, "bucket '{bucket}' já existe"),
            BucketIsPlaintext { bucket } => {
                write!(formatter, "'{bucket}' está em TEXTO PURO — encripte antes: sbox encrypt {bucket}")
            }

            InvalidSettings { line } => {
                write!(formatter, ".sbox, linha {line}: não entendi — o formato é proton-pass: pass://cofre/item/campo")
            }
            InvalidProtonPassReference(reference) => {
                write!(formatter, "'{reference}' não é um endereço do Proton Pass — use pass://cofre/item/campo")
            }
            ProtonPassNotInstalled => {
                write!(formatter, "a chave está no Proton Pass, mas não achei o `pass-cli` (PATH ou PASS_CLI_BIN)")
            }
            ProtonPassLoggedOut => write!(formatter, "sem login no Proton Pass — entre com: pass-cli login"),
            ProtonPassUnreachable => write!(
                formatter,
                "sem conexão com o Proton Pass, e a chave do cofre está lá (offline, só com a chave de recuperação)"
            ),
            ProtonPassItemNotFound { reference } => {
                write!(formatter, "{reference} não existe no Proton Pass — confira o .sbox do cofre")
            }
            ProtonPassFailed { status, standard_error } => {
                write!(formatter, "pass-cli falhou (código {status})")?;
                if !standard_error.is_empty() {
                    write!(formatter, ":\n{standard_error}")?;
                }
                Ok(())
            }
            BucketDoesNotOpen { bucket, reason } => write!(formatter, "{bucket} não abre: {reason}"),
            DoctorFoundProblems { count } => write!(formatter, "{count} problema(s) encontrado(s)"),

            InvalidKey => write!(formatter, "nome de chave inválido"),
            SecretNotFound { key, bucket } => {
                write!(formatter, "'{key}' não existe em {bucket} — veja `sbox show {bucket}`")
            }
            InvalidEnvironmentName { key } => write!(formatter, "'{key}' não serve como variável de ambiente"),
            EmptyValue => write!(formatter, "valor vazio, nada foi gravado"),
            ValuesDoNotMatch => write!(formatter, "os valores não batem, nada foi gravado"),
            Cancelled => write!(formatter, "cancelado"),
            NoTerminal => write!(formatter, "sem terminal para perguntar (passe o valor pelo stdin ou use --dialog)"),
            EmptyStandardInput => write!(
                formatter,
                "stdin vazio, nada foi gravado — sem terminal, use --dialog para perguntar numa janela \
                 (valor vazio de propósito: sbox set <bucket> <CHAVE> \"\")"
            ),
            DialogWithValue => write!(formatter, "set: use --dialog ou o valor na linha de comando, não os dois"),
            NoDialog => write!(
                formatter,
                "sem janela para perguntar: o --dialog precisa de sessão gráfica e, no Linux, de zenity ou kdialog"
            ),

            SopsFailed { subcommand, status, standard_error } => {
                write!(formatter, "sops {subcommand} falhou (código {status})")?;
                if !standard_error.is_empty() {
                    write!(formatter, ":\n{standard_error}")?;
                }
                Ok(())
            }
            SopsReturnedPlaintext => {
                write!(formatter, "o sops terminou sem erro mas não devolveu um arquivo encriptado — nada foi gravado")
            }
            InvalidJSON { reason, offset } => {
                write!(formatter, "JSON inválido vindo do sops ({reason}, byte {offset})")
            }
            NestedValuesUnsupported => {
                write!(formatter, "valores aninhados (mapas/listas) não são suportados — só CHAVE: valor")
            }

            LaunchFailed { program, reason } => write!(formatter, "não consegui executar `{program}`: {reason}"),
            ClipboardFailed { tool, status } => write!(formatter, "{tool} falhou (código {status})"),
            PasteboardFailed => write!(
                formatter,
                "não consegui escrever na área de transferência do macOS (NSPasteboard) — sem sessão gráfica?"
            ),
            DialogFailed { tool, status, standard_error } => {
                write!(formatter, "{tool} falhou (código {status})")?;
                if !standard_error.is_empty() {
                    write!(formatter, ":\n{standard_error}")?;
                }
                Ok(())
            }
            FileAlreadyExists { path } => write!(formatter, "{path} já existe"),
            FileOperationFailed { action, path, reason } => write!(formatter, "não consegui {action} {path}: {reason}"),
        }
    }
}

/// O `guard` da Swift: `guard!(condição, else: erro)` sai da função com
/// `Err(erro)` quando a condição é falsa. Fica visível em todos os módulos
/// porque o `main.rs` declara `#[macro_use] mod error` antes dos outros.
macro_rules! guard {
    ($condition:expr, else: $error:expr) => {
        if !$condition {
            return Err($error);
        }
    };
}
