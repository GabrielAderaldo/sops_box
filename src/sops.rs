// SPDX-FileCopyrightText: 2026 Gabriel Vieira Soriano Aderaldo
// SPDX-License-Identifier: AGPL-3.0-or-later

// O binário `sops`. Todo comando roda com o diretório atual = cofre, porque o
// sops procura o `.sops.yaml` subindo a partir do arquivo. Todo código de saída
// é conferido: falha silenciosa aqui significa secret perdido.

use crate::bucket::{Bucket, Secret};
use crate::error::{Result, SboxError};
use crate::json::{JSONDecoder, JSONEncoder};
use crate::process::{Process, ProcessInfo, StandardInput, StandardOutput};
use crate::proton_pass::ProtonPass;

/// O comando que imprime a chave age (sops ≥ 3.10).
const KEY_COMMAND_VARIABLE: &str = "SOPS_AGE_KEY_CMD";
/// O Proton Pass exige um motivo quando quem lê é um agente, e o registra.
const AGENT_REASON_VARIABLE: &str = "PROTON_PASS_AGENT_REASON";

/// Como o sops começa o erro quando nenhuma chave abre o arquivo. Ele para aí,
/// antes de alterar qualquer coisa.
const NO_KEY_MESSAGE: &str = "Failed to get the data key";

/// `sops edit` sai com 200 quando o arquivo não foi alterado — não é erro.
const EDIT_UNCHANGED_STATUS: i32 = 200;

pub struct Sops {
    executable: String,
    proton_pass: Option<ProtonPass>,
}

impl Sops {
    /// `$SOPS_BIN`, ou `sops` do PATH.
    pub fn from_environment(proton_pass: Option<ProtonPass>) -> Sops {
        // Quem já exportou `SOPS_AGE_KEY_CMD` escolheu outra origem: ela vence.
        let proton_pass = proton_pass.filter(|_| ProcessInfo::environment(KEY_COMMAND_VARIABLE).is_none());
        Sops { executable: ProcessInfo::environment("SOPS_BIN").unwrap_or_else(|| "sops".into()), proton_pass }
    }

    pub fn proton_pass(&self) -> Option<&ProtonPass> {
        self.proton_pass.as_ref()
    }

    /// A primeira linha de `sops --version`, sem procurar atualizações na rede.
    pub fn version(&self) -> Result<String> {
        let output = self.run(["--version", "--disable-version-check"], StandardInput::Nothing)?;
        Ok(String::from_utf8_lossy(&output).lines().next().unwrap_or_default().to_owned())
    }

    pub fn decrypt(&self, bucket: &Bucket) -> Result<Vec<Secret>> {
        let json = self.run(["decrypt", "--output-type", "json", &bucket.file_name], StandardInput::Nothing)?;
        JSONDecoder::decode_secrets(&json)
    }

    /// Cria ou atualiza in-place. O valor vai pelo stdin (`--value-stdin`).
    pub fn set(&self, secret: &Secret, bucket: &Bucket) -> Result<()> {
        let key_path = JSONEncoder::encode_key_path(&secret.key);
        let value = JSONEncoder::encode_string(&secret.value).into_bytes();
        self.run(["set", "--value-stdin", &bucket.file_name, &key_path], StandardInput::Data(value))?;
        Ok(())
    }

    pub fn unset(&self, key: &str, bucket: &Bucket) -> Result<()> {
        let key_path = JSONEncoder::encode_key_path(key);
        self.run(["unset", &bucket.file_name, &key_path], StandardInput::Nothing)?;
        Ok(())
    }

    /// Encripta YAML vindo da memória e devolve o ciphertext — o plaintext nunca
    /// toca o disco. `--filename-override` faz o nome casar com o `path_regex`
    /// do `.sops.yaml`.
    pub fn encrypt(&self, yaml: &str, bucket: &Bucket) -> Result<Vec<u8>> {
        let ciphertext = self.run(
            [
                "encrypt",
                "--input-type",
                "yaml",
                "--output-type",
                "yaml",
                "--filename-override",
                &bucket.file_name,
                "/dev/stdin",
            ],
            StandardInput::Data(yaml.as_bytes().to_vec()),
        )?;
        // Código 0 não basta: sem o bloco `sops:` a saída não é um bucket encriptado.
        let text = String::from_utf8_lossy(&ciphertext);
        guard!(text.starts_with("sops:") || text.contains("\nsops:"), else: SboxError::SopsReturnedPlaintext);
        Ok(ciphertext)
    }

    pub fn encrypt_in_place(&self, bucket: &Bucket) -> Result<()> {
        self.run(["encrypt", "-i", &bucket.file_name], StandardInput::Nothing)?;
        Ok(())
    }

    /// Abre o bucket no `$EDITOR`, com o terminal do usuário.
    pub fn edit(&self, bucket: &Bucket) -> Result<()> {
        let result = self
            .process("edit")
            .arguments(["edit", &bucket.file_name])
            .standard_input(StandardInput::Inherited)
            .standard_output(StandardOutput::Inherited)
            .run_until_exit()?;
        guard!(
            result.succeeded() || result.termination_status == EDIT_UNCHANGED_STATUS,
            else: self.edit_failure(result.termination_status)
        );
        Ok(())
    }

    /// Roda `sops <arguments>` e devolve o stdout; código ≠ 0 vira erro com o stderr do sops.
    fn run<const COUNT: usize>(&self, arguments: [&str; COUNT], input: StandardInput) -> Result<Vec<u8>> {
        let attempt = |input: StandardInput| {
            self.process(arguments[0])
                .arguments(arguments)
                .standard_input(input)
                .standard_output(StandardOutput::Captured)
                .run_until_exit()
        };
        let mut result = attempt(input.clone())?;
        if let Some(proton_pass) = &self.proton_pass
            && !result.succeeded()
            && result.standard_error_text().contains(NO_KEY_MESSAGE)
        {
            // Ou o Proton Pass diz por que não entrega a chave, ou a falha já
            // passou e vale tentar de novo, uma vez só.
            proton_pass.check_access()?;
            result = attempt(input)?;
        }
        guard!(
            result.succeeded(),
            else: SboxError::SopsFailed {
                subcommand: arguments[0].into(),
                status: result.termination_status,
                standard_error: result.standard_error_text(),
            }
        );
        Ok(result.standard_output)
    }

    /// O sops, já sabendo de onde vem a chave. A variável vai só para ele: o
    /// comando do `run` não a recebe.
    fn process(&self, subcommand: &str) -> Process {
        let process = Process::new(&self.executable);
        let Some(proton_pass) = self.proton_pass.as_ref().filter(|_| needs_private_key(subcommand)) else {
            return process;
        };
        let process = process.environment_variable(KEY_COMMAND_VARIABLE, &proton_pass.key_command());
        if ProcessInfo::environment(AGENT_REASON_VARIABLE).is_some() {
            return process;
        }
        process.environment_variable(AGENT_REASON_VARIABLE, &format!("sbox: sops {subcommand}"))
    }

    /// O `edit` usa o terminal do usuário: não dá para ler o erro do sops nem
    /// repetir sozinho. Se for a chave que está falhando, diz isso.
    fn edit_failure(&self, status: i32) -> SboxError {
        let key_failure = self.proton_pass.as_ref().and_then(|proton_pass| proton_pass.check_access().err());
        key_failure.unwrap_or_else(|| SboxError::SopsFailed {
            subcommand: "edit".into(),
            status,
            standard_error: String::new(),
        })
    }
}

/// Encriptar usa só a chave pública do `.sops.yaml`; o resto precisa da privada.
fn needs_private_key(subcommand: &str) -> bool {
    matches!(subcommand, "decrypt" | "set" | "unset" | "edit")
}
