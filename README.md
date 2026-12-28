<h1 align="center">
  <img src="./docs/assets/coreshift.svg" alt="CoreShift" width="100%">
</h1>

<p align="center">
  <strong>Automação de tarefas e perfis de jogos para Windows x64</strong><br>
  Desenvolvido em <a href="https://rust-lang.org/">Rust</a> com interface em <a href="https://iced.rs/">Iced</a>
</p>

<p align="center">
  <a href="#primeiro-perfil">Primeiro perfil</a> ·
  <a href="#alttab-no-cs2">Alt+Tab no CS2</a> ·
  <a href="#recursos">Recursos</a> ·
  <a href="#como-compilar">Como compilar</a> ·
  <a href="#testes">Testes</a> ·
  <a href="#dados-locais">Dados locais</a>
</p>

O **CoreShift** automatiza tarefas que antes exigiam vários passos no Windows. Na mesma janela, você ajusta a privacidade do sistema, compara servidores DNS e atualiza programas pelo WinGet.

Configure um perfil para cada jogo. Com o monitoramento ligado, o CoreShift aplica seus ajustes quando o jogo abre e restaura o desktop quando a última instância fecha.

O projeto nasceu para corrigir a tela preta ao usar [**Alt+Tab no CS2**](#alttab-no-cs2). Novas automações estão nos planos.

![Tela Perfis de jogos do CoreShift com as opções de vídeo, desempenho e teclado do CS2](./docs/assets/perfis-de-jogos.png)

> [!IMPORTANT]
> O CoreShift está em desenvolvimento e altera configurações do Windows. Faça o primeiro teste com o jogo fechado.
>
> Evite usar dois gerenciadores de vídeo ou energia ao mesmo tempo. Se o rodapé mostrar **controle simultâneo bloqueado**, como na imagem, feche o Utility Gamer e reabra o CoreShift antes do teste.

## Primeiro perfil

1. Abra o [aplicativo compilado](#como-compilar) e selecione **Perfis de jogos → Novo perfil**.
2. Dê um nome ao perfil, escolha o executável em **Procurar .exe** e clique em **Salvar perfil**.
3. Ative **Aplicar resolução ao abrir o jogo** e escolha o monitor, a resolução, a taxa de atualização e a escala.
4. Em **Ao fechar o jogo**, selecione **Restaurar modo anterior**.
5. Se o monitoramento estiver pausado, clique em **Ativar monitoramento**.
6. Clique em **Testar 10 s**. Use **Cancelar teste** se quiser voltar antes do fim da contagem.
7. Abra o jogo só depois de confirmar que o desktop voltou à resolução original.

O monitoramento continua ativo entre partidas. Para encerrar o aplicativo pela bandeja do Windows, escolha **Sair do CoreShift** no menu do ícone.

## Alt+Tab no CS2

No teste, o CS2 rodava em tela cheia a **1920 × 1440** (4:3) e o desktop em **2560 × 1440**, ambos a **200 Hz**.

Ao perder o foco, o CS2 pedia ao Windows que restaurasse o [modo de vídeo salvo no Registro](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-changedisplaysettingsexw). O Windows voltava à resolução do desktop e o CoreShift reaplicava a do jogo. Essas duas trocas deixavam a tela preta por alguns segundos.

O Alt+Tab ficou instantâneo nesse teste quando o CoreShift sincronizou o padrão do Windows com o modo do jogo. Em **Perfis de jogos → Vídeo**, escolha a resolução e a taxa de atualização que você usa no CS2 e ative **Evitar troca de tela no Alt+Tab**.

![Opção Evitar troca de tela no Alt+Tab ativada no perfil do CS2](./docs/assets/alt-tab-cs2.png)

1. **Ao abrir o CS2**, o CoreShift salva o modo ativo e o padrão do Windows no diário de recuperação. Em seguida, ajusta ambos para o modo do jogo. Se não conseguir ler o padrão original, altera apenas o modo ativo.
2. **No Alt+Tab**, com os dois modos iguais, o Windows já usa a resolução e a frequência que o CS2 pede para restaurar. O desktop continua em 4:3 porque o CoreShift acompanha o processo do jogo, mesmo quando outra janela está em foco.
3. **Quando a última instância fecha**, o CoreShift restaura o padrão original do Windows e aplica o modo de retorno do perfil. No exemplo, o desktop volta a 2560 × 1440 a 200 Hz.

Como o CoreShift ajusta a resolução do monitor, o jogo pode continuar em tela cheia com [**Independent Flip**](https://learn.microsoft.com/en-us/windows/win32/direct3ddxgi/for-best-performance--use-dxgi-flip-model). Nesse modo, os quadros podem ir direto para a tela. Se outra janela cobrir o jogo, o Windows decide se mantém esse modo ou volta a compor a imagem.

Se o CoreShift parar durante a partida, reabra o aplicativo e confira os avisos de recuperação antes de iniciar outro jogo.

## Recursos

| Área | O que você pode fazer |
| --- | --- |
| **Perfis de jogos** | Escolher o modo de vídeo e o plano de energia, bloquear a tecla Windows e definir prioridades de CPU e GPU por processo. |
| **Sistema** | Consultar 18 ajustes de jogos, interface, sugestões e privacidade. Gerenciar a Game Bar da sua conta e o serviço DVR do computador. |
| **Redes** | Comparar o tempo de resposta dos provedores DNS pela mediana de cinco consultas e configurar o DNS IPv4 do adaptador. |
| **Atualizações** | Consultar e atualizar programas pelo WinGet. |
| **Preferências** | Escolher a cor e a densidade da interface. Configurar a inicialização com o Windows e o comportamento na bandeja. |

> [!WARNING]
> As alterações em **Sistema** e **Redes** continuam valendo depois da partida.
>
> - A cópia dos valores anteriores dos 18 ajustes de Sistema fica na memória até o aplicativo encerrar.
> - Em Redes, **Restaurar** ativa o DNS automático. Se você usa DNS manual, anote os endereços antes de alterá-los.
> - Desligar **Game Bar (esta conta)** remove o pacote da sua conta. Para desativar só o atalho, use **Bloquear atalho Win+G**.

## Como compilar

No **Windows x64**, instale o [rustup](https://rustup.rs/). Verifique se o `PATH` inclui um `dlltool` funcional ou o `llvm-dlltool.exe` do [LLVM-MinGW](https://github.com/mstorsjo/llvm-mingw/releases).

Abra o PowerShell na raiz do projeto e instale a versão GNU do Rust.

```powershell
rustup toolchain install stable-x86_64-pc-windows-gnu
```

Na mesma sessão, remapeie os caminhos para evitar que o nome da sua pasta de usuário apareça no executável. O bloco também seleciona o `llvm-dlltool.exe` quando disponível.

```powershell
$repo = (Get-Location).Path
$flags = @(
    "--remap-path-prefix=$($env:USERPROFILE)=/local"
    "--remap-path-prefix=$($env:USERPROFILE.Replace('\','/'))=/local"
    "--remap-path-prefix=$repo=/coreshift"
    "--remap-path-prefix=$($repo.Replace('\','/'))=/coreshift"
)
if (Get-Command llvm-dlltool.exe -ErrorAction SilentlyContinue) {
    $flags += @('-C', 'dlltool=llvm-dlltool.exe')
}
$env:CARGO_ENCODED_RUSTFLAGS = $flags -join [char]31
```

Compile o aplicativo com o [manifesto da interface](./prototipo-iced/Cargo.toml). A segunda linha abre a janela do CoreShift.

```powershell
cargo +stable-x86_64-pc-windows-gnu build --manifest-path prototipo-iced/Cargo.toml --release --target x86_64-pc-windows-gnu --locked
.\prototipo-iced\target\x86_64-pc-windows-gnu\release\coreshift-preview.exe
```

## Testes

O primeiro comando testa o [núcleo](./crates/coreshift-core) e a [integração com o Windows](./crates/coreshift-windows). O segundo testa a interface e verifica quais bibliotecas o executável x64 importa.

```powershell
cargo +stable-x86_64-pc-windows-gnu test --workspace --locked
cargo +stable-x86_64-pc-windows-gnu test --manifest-path prototipo-iced/Cargo.toml --release --target x86_64-pc-windows-gnu --locked
```

## Dados locais

O CoreShift guarda perfis, preferências, diário de recuperação, backup do DVR e logs em `%LOCALAPPDATA%\CoreShift`. Mantenha esses arquivos em privado. Os perfis e o diário podem conter caminhos completos.

Os novos registros de sessão omitem o nome e o caminho do perfil. Logs antigos podem conter esses dados. Ao relatar um problema, confira as informações dos monitores e compartilhe apenas o trecho necessário de `logs\coreshift.log`.

## Distribuição e uso da marca

O código do CoreShift é licenciado exclusivamente sob a [GNU GPL versão 3 (`GPL-3.0-only`)](./LICENSE). Ao distribuir uma versão modificada, mantenha essa licença e identifique as alterações. Se distribuir o executável, disponibilize aos destinatários o código-fonte correspondente conforme a seção 6 da GPL.

**Para distribuir uma versão modificada como produto próprio, use outro nome, logotipo e ícone.** Você pode citar o CoreShift como projeto de origem. Consulte a [política de uso da marca](./TRADEMARKS.md).

A família Plus Jakarta Sans mantém a [SIL Open Font License 1.1](./prototipo-iced/assets/fonts/OFL.txt). As dependências de terceiros mantêm suas respectivas licenças.
