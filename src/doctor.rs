// SPDX-FileCopyrightText: 2026 Gabriel Vieira Soriano Aderaldo
// SPDX-License-Identifier: AGPL-3.0-or-later

// `sbox doctor`: confere, na ordem em que as coisas dependem umas das outras,
// tudo que precisa funcionar para abrir um bucket. Nunca mostra valores.

use crate::console::Style;
use crate::error::{Result, SboxError};
use crate::sops::Sops;
use crate::vault::Vault;

pub struct Doctor {
    problem_count: usize,
}

impl Doctor {
    pub fn examine(vault: &Vault, sops: &Sops) -> Result<()> {
        let mut doctor = Doctor { problem_count: 0 };
        doctor.report_healthy(&format!("cofre em {}", vault.directory));

        let sops_works = doctor.check(sops.version().map(|version| format!("sops responde: {version}")));
        let key_is_reachable = match sops.proton_pass() {
            Some(proton_pass) => doctor.check(
                proton_pass.check_access().map(|()| format!("chave lida do Proton Pass: {}", proton_pass.reference())),
            ),
            None => {
                doctor.report_healthy("chave: a do próprio sops (sem .sbox no cofre)");
                true
            }
        };

        let mut encrypted_buckets = Vec::new();
        for bucket in vault.buckets(false)? {
            let summary = bucket.summarize()?;
            if !summary.is_encrypted {
                let problem = SboxError::BucketIsPlaintext { bucket: bucket.name().into() };
                doctor.check(Err(problem));
                continue;
            }
            if summary.recipient_count == 1 {
                doctor.report_warning(&format!(
                    "{}: só uma chave abre este bucket — perdê-la é perder os segredos",
                    bucket.name()
                ));
            }
            encrypted_buckets.push(bucket);
        }

        // Um bucket basta para provar que a chave serve, e cada leitura pode
        // custar segundos quando a chave vem da rede.
        match encrypted_buckets.first() {
            Some(bucket) if sops_works && key_is_reachable => {
                let outcome = sops.decrypt(bucket).map(|_| format!("a chave abre {}", bucket.name()));
                doctor.check(outcome.map_err(|error| SboxError::BucketDoesNotOpen {
                    bucket: bucket.name().into(),
                    reason: Box::new(error),
                }));
            }
            Some(_) => {}
            None => doctor.report_warning("nenhum bucket encriptado para testar a chave"),
        }

        guard!(doctor.problem_count == 0, else: SboxError::DoctorFoundProblems { count: doctor.problem_count });
        Ok(())
    }

    fn check(&mut self, outcome: Result<String>) -> bool {
        match outcome {
            Ok(message) => {
                self.report_healthy(&message);
                true
            }
            Err(error) => {
                self.problem_count += 1;
                println!("{}", Style::Failure.paint(&format!("✗ {error}")));
                false
            }
        }
    }

    fn report_healthy(&self, message: &str) {
        println!("{}", Style::Success.paint(&format!("✓ {message}")));
    }

    fn report_warning(&self, message: &str) {
        println!("{}", Style::Warning.paint(&format!("⚠ {message}")));
    }
}
