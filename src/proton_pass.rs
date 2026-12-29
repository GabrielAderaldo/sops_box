// SPDX-FileCopyrightText: 2026 Gabriel Vieira Soriano Aderaldo
// SPDX-License-Identifier: AGPL-3.0-or-later

// A chave age guardada no Proton Pass. O sbox nunca vê a chave: ele diz ao sops
// (`SOPS_AGE_KEY_CMD`) qual comando a imprime, e ela vai do `pass-cli` ao sops
// por um pipe.

use std::io::ErrorKind;

use crate::error::{Result, SboxError};
use crate::process::{Process, ProcessInfo, StandardOutput};

const REFERENCE_SCHEME: &str = "pass://";

pub struct ProtonPass {
    executable: String,
    /// `pass://<cofre>/<item>/<campo>`: o endereço da chave, não a chave.
    reference: String,
}

impl ProtonPass {
    /// `$PASS_CLI_BIN`, ou `pass-cli` do PATH.
    pub fn new(reference: &str) -> Result<ProtonPass> {
        guard!(is_valid_reference(reference), else: SboxError::InvalidProtonPassReference(reference.into()));
        Ok(ProtonPass {
            executable: ProcessInfo::environment("PASS_CLI_BIN").unwrap_or_else(|| "pass-cli".into()),
            reference: reference.into(),
        })
    }

    pub fn reference(&self) -> &str {
        &self.reference
    }

    /// O valor de `SOPS_AGE_KEY_CMD`. O sops separa as palavras como um shell,
    /// então cada uma vai entre aspas (nomes de cofre costumam ter espaço).
    pub fn key_command(&self) -> String {
        [self.executable.as_str(), "item", "view", &self.reference].map(quoted_for_shell).join(" ")
    }

    /// Pede a chave com a saída em `/dev/null`, só para saber se dá certo. O sops embrulha a
    /// falha do `pass-cli` em dezenas de linhas; aqui ela ganha nome.
    pub fn check_access(&self) -> Result<()> {
        let result = Process::new(&self.executable)
            .arguments(["item", "view", &self.reference])
            .standard_output(StandardOutput::OnlyErrorsCaptured)
            .run_until_exit()
            .map_err(|error| match error {
                SboxError::LaunchFailed { reason, .. } if reason.kind() == ErrorKind::NotFound => {
                    SboxError::ProtonPassNotInstalled
                }
                other => other,
            })?;
        if result.succeeded() {
            return Ok(());
        }
        let standard_error = result.standard_error_text();
        let mentions = |fragment: &str| standard_error.contains(fragment);
        Err(if mentions("requires an authenticated client") {
            SboxError::ProtonPassLoggedOut
        } else if mentions("failed to connect to host") || mentions("Error sending request") {
            SboxError::ProtonPassUnreachable
        } else if mentions("Could not find") {
            SboxError::ProtonPassItemNotFound { reference: self.reference.clone() }
        } else {
            SboxError::ProtonPassFailed { status: result.termination_status, standard_error }
        })
    }
}

/// Exige cofre, item e campo: sem o campo, o `pass-cli` imprime o item inteiro.
fn is_valid_reference(reference: &str) -> bool {
    let Some(path) = reference.strip_prefix(REFERENCE_SCHEME) else { return false };
    path.split('/').count() == 3 && path.split('/').all(|part| !part.trim().is_empty())
}

fn quoted_for_shell(word: &str) -> String {
    format!("'{}'", word.replace('\'', r"'\''"))
}
