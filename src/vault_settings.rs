// SPDX-FileCopyrightText: 2026 Gabriel Vieira Soriano Aderaldo
// SPDX-License-Identifier: AGPL-3.0-or-later

// O arquivo `.sbox`, opcional, na raiz do cofre: linhas `nome: valor`. Só guarda
// endereços, nunca segredos, então pode ser versionado com o cofre.

use crate::error::{Result, SboxError};
use crate::file_manager::FileManager;
use crate::proton_pass::ProtonPass;

pub const SETTINGS_FILE_NAME: &str = ".sbox";

pub struct VaultSettings {
    /// De onde vem a chave age. `None`: o sops procura sozinho, como sempre.
    pub proton_pass: Option<ProtonPass>,
}

impl VaultSettings {
    /// Lê o `.sbox` do diretório atual (o cofre).
    pub fn load() -> Result<VaultSettings> {
        let mut settings = VaultSettings { proton_pass: None };
        if !FileManager::file_exists(SETTINGS_FILE_NAME) {
            return Ok(settings);
        }
        let contents = FileManager::contents(SETTINGS_FILE_NAME)?;
        for (index, line) in String::from_utf8_lossy(&contents).lines().enumerate() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            // Nome desconhecido é erro: ignorar um engano de digitação faria o
            // sbox procurar a chave no lugar errado sem avisar.
            match line.split_once(':') {
                Some(("proton-pass", reference)) => settings.proton_pass = Some(ProtonPass::new(reference.trim())?),
                _ => return Err(SboxError::InvalidSettings { line: index + 1 }),
            }
        }
        Ok(settings)
    }
}
