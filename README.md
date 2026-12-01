# NarraRust

Estúdio local de narração com roteiro por blocos, múltiplas tomadas WAV e exportação. O aplicativo usa Rust estável, eframe/egui, CPAL, Hound, Rodio, Serde e rfd.

## Requisitos no Windows

- Rust estável e Cargo (`rustup`): https://rustup.rs/
- MSVC C++ Build Tools / Visual Studio Build Tools com ferramentas de desktop C++ (necessários para compilar dependências nativas de áudio e janela).
- Windows 10/11 e um dispositivo de entrada/saída de áudio.

## Compilar e iniciar

Execute `BUILD.bat` para compilar em release. Ele cria `NarraRust.exe` na pasta do projeto e também `target\release\narrarust.exe`; abra o executável diretamente, sem terminal. As preferências e o último projeto ficam em `%APPDATA%\NarraRust\settings.json`.

## Baixar e distribuir pelo GitHub

Quem só quer usar o app deve baixar `NarraRust-Windows-x64.zip` em **Releases**, extrair a pasta e abrir `NarraRust.exe`. Não precisa instalar Rust nem compilar. O pacote inclui `ffmpeg.exe` e as DLLs necessárias ao lado do app, então WAV, MP3 e AAC ficam disponíveis sem instalar FFmpeg à parte. Não mova o `ffmpeg.exe` ou as DLLs para outra pasta.

O ZIP de **Code → Download ZIP** contém apenas o código-fonte. Para gerar o pacote portátil sem usar comandos: envie esta pasta ao GitHub, abra **Releases → Draft a new release**, crie a tag `v1.0.0`, escolha `main` como destino e publique a Release. O workflow do GitHub Actions compila o executável, baixa e verifica a build LGPL do FFmpeg, inclui os avisos e a licença e anexa o ZIP pronto à Release. Também publica o código-fonte do FFmpeg 9.1 e um checksum SHA-256. Em pushes, pull requests e execuções manuais, o pacote também fica disponível como artefato da execução do workflow.

Para criar um pacote localmente, compile com `BUILD.bat`; MP3/AAC só ficam disponíveis se `ffmpeg.exe` e as DLLs de uma build compatível estiverem ao lado do executável ou se o FFmpeg estiver no `PATH`.

## Uso

1. Pressione **Novo** e **Importar roteiro** para TXT ou Markdown; parágrafos separados por linha vazia viram blocos. Títulos Markdown e linhas entre colchetes começam como orientação não narrável.
2. Edite o texto central. Use **+ Adicionar bloco**, **Dividir após linha** e a caixa **Narrar** para organizar o roteiro. Reordene os blocos pelas setas no painel lateral.
3. Escolha o microfone no seletor inferior e use **Testar mic** para conferir o nível. F9 inicia e encerra uma tomada. A gravação usa o formato e os canais padrão do dispositivo, salva o áudio capturado sem filtro posterior e solicita ao Windows a categoria Speech para permitir os efeitos de microfone oferecidos pelo driver. Cada tomada nova recebe outro arquivo e não substitui as anteriores.
4. Selecione uma tomada na lista do bloco e use F8 para ouvir. Alterações no texto marcam tomadas como potencialmente desatualizadas.
5. **Salvar** grava `project.json`, `roteiro.txt` e mantém os WAVs na pasta do projeto. Ctrl+S salva; Alt+seta navega entre blocos.
6. **Exportar** salva as tomadas individuais e a mixagem no formato padrão escolhido nas opções (WAV, MP3 ou AAC). O pacote de Releases já inclui o FFmpeg para MP3/AAC.
7. **Abrir** seleciona o `project.json` ou qualquer arquivo da pasta do projeto.

## Teste manual de microfone no Windows

- Inicie o aplicativo sem microfone e confirme que o erro é exibido sem travar.
- Conecte/desconecte dispositivos, atualize a lista e verifique o acesso permitido nas configurações de privacidade do Windows.
- Grave alguns segundos falando e também em silêncio; pare e confirme que a tomada aparece e abre num reprodutor WAV.
- Faça uma segunda tomada e confirme que a primeira continua na pasta.
- Reproduza cada tomada e confirme que F8 alterna entre tocar e parar.
- Grave e tente fechar: o aplicativo deve bloquear o fechamento até parar a gravação.
- Exporte blocos e mixagem e verifique a ordem e o silêncio entre os blocos.

## Observações

A gravação preserva taxa e canais padrão do dispositivo em PCM de 16 bits. Strings da interface ficam em `strings/pt.json`, `strings/en.json` e `strings/es.json`; o idioma inicial segue o sistema e cai para inglês quando o sistema usa outro idioma. A primeira execução mostra a tela de boas-vindas e permite configurar tema, idioma e formato padrão. A categoria Speech é apenas uma solicitação ao Windows; efeitos de microfone dependem do driver.
