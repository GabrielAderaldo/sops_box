# SPDX-FileCopyrightText: 2026 Gabriel Vieira Soriano Aderaldo
# SPDX-License-Identifier: AGPL-3.0-or-later

# Chave age no Proton Pass (`.sbox`) e `doctor`, com um pass-cli falso: a suíte
# não depende de conta nem de internet.

use strict;
use warnings;
use FindBin;
use lib "$FindBin::Bin/lib";
use Sbox::Test;
use Test::More;

plan skip_all => 'a versão Windows ainda não lê o .sbox' if IS_WINDOWS;

# Um cofre cuja chave não está no keys.txt: só abre se o sbox souber buscá-la.
my $vault = new_vault();
my ($key_file, $recovery_file) = ("$ROOT/chave", "$ROOT/recuperacao");
run_command(['age-keygen', '-o', $_]) for $key_file, $recovery_file;

sub public_key { trim_trailing_newlines(run_command(['age-keygen', '-y', $_[0]])->{out}) }

sub encrypt_for {
    my $recipients = join(',', map { public_key($_) } @_);
    write_file("$vault/.sops.yaml", qq(creation_rules:\n  - path_regex: \\.enc\\.yaml\$\n    age: "$recipients"\n));
}

my ($calls_file, $reasons_file) = ("$ROOT/pass-chamadas", "$ROOT/pass-motivos");
my $pass_cli = make_tool('pass-cli', <<'PERL');
sub record { open(my $file, '>>', $_[0]) or die $!; print {$file} "$_[1]\n"; close($file) }
record($ENV{FAKE_PASS_CALLS}, join(' ', @ARGV));
record($ENV{FAKE_PASS_REASONS}, $ENV{PROTON_PASS_AGENT_REASON} // 'sem motivo');
# FAKE_PASS_FAILS: quantas chamadas falham antes de o Proton "voltar".
open(my $calls, '<', $ENV{FAKE_PASS_CALLS}) or die $!;
my $count = () = <$calls>;
if ($count <= ($ENV{FAKE_PASS_FAILS} // 0)) { print STDERR "falha passageira\n"; exit 1 }
if ($ENV{FAKE_PASS_ERROR}) { print STDERR "Caused by:\n    0: $ENV{FAKE_PASS_ERROR}\n"; exit 1 }
open(my $key, '<', $ENV{FAKE_PASS_KEY}) or die $!;
print while <$key>;
PERL

# Opções do sbox com o pass-cli falso, mais as variáveis dadas.
sub faked {
    my (%environment) = @_;
    return (env => {
        PASS_CLI_BIN => $pass_cli, FAKE_PASS_CALLS => $calls_file, FAKE_PASS_REASONS => $reasons_file,
        FAKE_PASS_KEY => $key_file, FAKE_PASS_ERROR => undef, PROTON_PASS_AGENT_REASON => undef,
        SOPS_AGE_KEY_CMD => undef, %environment,
    });
}

my @get = qw(get b T);
my $reference = "pass://Cofre d'Água/sops age/chave";

encrypt_for($key_file);
sbox(['new', 'b'], faked());
ok(sbox([qw(set b T x)], faked())->{status} != 0, 'sem .sbox, a chave do Proton não é usada');
ok(!-e $calls_file, '…e o pass-cli nem é chamado');

write_file("$vault/.sbox", "# onde está a chave\n\nproton-pass: $reference\n");
is(sbox(['new', 'outro'], faked())->{status}, 0, 'new não precisa da chave');
is(sbox(['ls'], faked())->{status} + sbox(['show', 'b'], faked())->{status}, 0, 'ls e show não precisam da chave');
ok(!-e $calls_file, '…e nenhum deles chama o pass-cli');

sbox([qw(set b T)], faked(), stdin => 'valor-ção');
is(sbox(\@get, faked())->{out}, 'valor-ção', 'set e get com a chave do Proton');
my %distinct_calls = map { $_ => 1 } split(/\n/, read_file($calls_file));
is(join('|', keys %distinct_calls), "item view $reference", 'endereço com espaço e aspa chega inteiro');
contains(read_file($reasons_file), 'sbox: sops decrypt', 'informa o motivo da leitura (agentes)');
write_file($reasons_file, '');
sbox(\@get, faked(PROTON_PASS_AGENT_REASON => 'meu'));
is(read_file($reasons_file), "meu\n", '…sem trocar o motivo de quem já deu um');

my $print = 'binmode STDOUT; print "$ENV{T}|", $ENV{SOPS_AGE_KEY_CMD} // ""';
is(sbox(['run', 'b', '--', $^X, '-e', $print], faked())->{out}, 'valor-ção|', 'run não repassa o comando da chave ao programa');
is(sbox(\@get, faked(FAKE_PASS_ERROR => 'x', SOPS_AGE_KEY_CMD => "cat '$key_file'"))->{out}, 'valor-ção',
    'SOPS_AGE_KEY_CMD do usuário vence o .sbox');

# Erros
sub error_when { sbox(\@get, faked(FAKE_PASS_ERROR => $_[0]))->{err} }
contains(error_when('This operation requires an authenticated client'), 'pass-cli login', 'sem login, diz como entrar');
contains(error_when('failed to connect to host'), 'sem conexão com o Proton Pass', 'sem internet, explica');
contains(error_when('Could not find item with name x'), 'confira o .sbox', 'item inexistente aponta o .sbox');
contains(error_when('algo novo'), 'algo novo', 'falha desconhecida é repassada');
is(line_count(error_when('failed to connect to host')), 1, 'o erro cabe numa linha');
contains(sbox(\@get, faked(PASS_CLI_BIN => '/nao/existe'))->{err}, 'não achei o `pass-cli`', 'sem pass-cli instalado, explica');
contains(sbox(\@get, faked(FAKE_PASS_KEY => $recovery_file))->{err}, 'sops decrypt falhou',
    'chave que não abre o cofre: repassa o erro do sops');

# Falha passageira do Proton: o sbox tenta mais uma vez, e só uma.
sub calls_during {
    my ($code) = @_;
    write_file($calls_file, '');
    my $result = $code->();
    return ($result, line_count(read_file($calls_file)));
}
my ($result, $calls) = calls_during(sub { sbox(\@get, faked(FAKE_PASS_FAILS => 1)) });
is($result->{out}, 'valor-ção', 'get se recupera de uma falha passageira');
is($result->{err}, '', '…sem mostrar o erro do sops');
is($calls, 3, '…com uma conferência e uma nova tentativa');
calls_during(sub { sbox([qw(set b R)], faked(FAKE_PASS_FAILS => 1), stdin => "linha 1\nlinha ção\n") });
is(sbox([qw(get b R)], faked())->{out}, "linha 1\nlinha ção\n", 'set se recupera e grava o valor inteiro');
calls_during(sub { sbox([qw(rm b R -y)], faked(FAKE_PASS_FAILS => 1)) });
ok(!file_matches("$vault/b.enc.yaml", qr/^R:/m), 'rm se recupera e remove a chave');
($result, $calls) = calls_during(sub { sbox(\@get, faked(FAKE_PASS_KEY => $recovery_file)) });
is($calls, 3, 'chave errada: não insiste além da segunda tentativa');
($result, $calls) = calls_during(sub { sbox(\@get, faked(FAKE_PASS_ERROR => 'failed to connect to host')) });
is($calls, 2, 'sem internet: explica sem tentar de novo');

# doctor
my $healthy = sbox(['doctor'], faked());
is($healthy->{status}, 0, 'doctor aprova um cofre saudável');
contains($healthy->{out}, 'só uma chave abre', 'doctor avisa quando só uma chave abre');
lacks($healthy->{out} . $healthy->{err}, 'valor-ção', 'doctor não mostra valores');
contains(sbox(['doctor'], faked(FAKE_PASS_KEY => $recovery_file))->{out}, 'b não abre', 'doctor diz qual bucket não abre');
ok(sbox(['doctor'], faked(FAKE_PASS_ERROR => 'failed to connect to host'))->{status} != 0, 'doctor falha sem acesso à chave');

# Chave de recuperação
encrypt_for($key_file, $recovery_file);
unlink("$vault/b.enc.yaml", "$vault/outro.enc.yaml");
sbox(['new', 'b'], faked());
sbox([qw(set b T)], faked(), stdin => 'ok');
lacks(sbox(['doctor'], faked())->{out}, 'só uma chave', 'com recuperação, o doctor não avisa');
is(sbox(\@get, faked(FAKE_PASS_ERROR => 'failed to connect to host', SOPS_AGE_KEY_FILE => $recovery_file))->{out}, 'ok',
    'sem internet, a chave de recuperação abre');

for my $line ('proton-pass: pass://Cofre/item', 'proton-pass: Cofre/item/chave', 'proton-pass:', 'protonpass: pass://a/b/c', 'lixo') {
    write_file("$vault/.sbox", "$line\n");
    contains(sbox(['ls'], faked())->{err}, 'pass://cofre/item/campo', ".sbox inválido é recusado: $line");
}

new_vault();
sbox(['new', 'comum']);
ok_run('doctor sem .sbox usa a chave do sops', 'doctor');

done_testing();
