# Avisos de componentes de terceiros

## FFmpeg

Os pacotes portáteis do NarraRust incluem uma build Windows x64 LGPL shared do FFmpeg 9.1, obtida do projeto comunitário FFmpeg-Builds, que também é listado na página de downloads do FFmpeg. O pacote não inclui variantes GPL ou nonfree.

- Projeto FFmpeg: https://ffmpeg.org/
- Fonte FFmpeg 9.1: https://github.com/FFmpeg/FFmpeg/tree/n9.1
- Build Windows e scripts: https://github.com/FFmpeg-Builds/FFmpeg-Builds
- Licença: GNU Lesser General Public License versão 2.1 ou posterior; veja `FFmpeg-LGPLv2.1.txt` no pacote.
- Configuração da build distribuída: `FFmpeg-Build-Configuration.txt` no pacote.

O FFmpeg é executado como um processo separado para exportar MP3 e AAC. Os binários upstream são distribuídos sem modificações. O arquivo `FFmpeg-9.1-Source.zip` acompanha o pacote na página de Releases do NarraRust.
