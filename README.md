# ReiZip — Guia do Projeto

Criador: Rogério Martins Tosta dos Anjos  
Contato: reizip5@gmail.com  
Pix para apoio: 90aa921e-ffb5-49fd-9d09-0b45105f92ea  
Banco: Banco do Brasil

---

## 1. Estrutura principal

O projeto deve ficar assim:

```text
reizip/
├─ package.json
├─ reizip_dev.bat
├─ src/
│  └─ index.html
└─ src-tauri/
   ├─ Cargo.toml
   ├─ tauri.conf.json
   ├─ capabilities/
   │  └─ default.json
   └─ src/
      └─ lib.rs
```

Arquivos importantes:

```text
src/index.html
Interface completa do ReiZip.

src-tauri/src/lib.rs
Backend Rust com compactação, imagens, vídeos, extração e abrir local.

src-tauri/Cargo.toml
Dependências Rust.

src-tauri/tauri.conf.json
Configuração do app, janela, ícone e permissões globais.

src-tauri/capabilities/default.json
Permissões do Tauri.

package.json
Comandos NPM.

reizip_dev.bat
Painel simples para rodar/testar/buildar.
```

---

## 2. Comandos principais

Rodar no PC:

```cmd
npm.cmd run dev
```

ou:

```cmd
npm.cmd run tauri dev
```

Gerar instalador/build Windows:

```cmd
npm.cmd run build
```

Ver informações do ambiente Tauri:

```cmd
npm.cmd run check
```

Instalar dependências:

```cmd
npm.cmd install
```

Build Android debug:

```cmd
npm.cmd run android:build
```

Localizar APKs:

```cmd
dir /s /b src-tauri\gen\android\app\build\outputs\apk\*.apk
```

---

## 3. Testes obrigatórios depois de cada atualização

Sempre que trocar algum arquivo importante, faça esta ordem:

### 3.1. Abrir o app

```cmd
npm.cmd run dev
```

Verificar:

```text
- app abre sem tela branca
- tela de abertura aparece
- botão Entrar agora funciona
- abas trocam normalmente
- tema claro/escuro funciona
```

### 3.2. Compactação

Teste com um arquivo pequeno `.txt`.

Verificar:

```text
- Escolher arquivos abre seletor
- arquivo aparece na lista
- botão Compactar agora funciona
- arquivo final é criado
- botão Abrir local abre o Explorer
```

### 3.3. Extração

Teste com um `.zip`.

Verificar:

```text
- escolher arquivo compactado
- extrair para Downloads/ReiZip Extraido
- arquivos aparecem na pasta final
```

### 3.4. Imagens

Teste:

```text
PNG -> JPG
JPG -> WEBP
WEBP -> PNG
```

Verificar:

```text
- imagem aparece na lista
- conversão salva na pasta ReiZip Imagens
- botão Abrir local funciona
```

### 3.5. Vídeos

Vídeo depende de FFmpeg instalado no Windows.

Verificar FFmpeg:

```cmd
ffmpeg -version
```

Se não funcionar, instalar FFmpeg e colocar no PATH.

Teste:

```text
- MP4 com preset Discord
- MP4 para WEBM
- extrair áudio MP3
```

---

## 4. FFmpeg

A aba Vídeos no Windows usa o FFmpeg pelo PATH do sistema.

Se aparecer erro dizendo que FFmpeg não foi encontrado:

```text
1. Instale o FFmpeg.
2. Coloque a pasta bin do FFmpeg no PATH.
3. Feche e abra o CMD.
4. Teste:
   ffmpeg -version
5. Rode o ReiZip novamente.
```

No Android, a aba de vídeos ainda precisa de uma solução específica de FFmpeg mobile. Por enquanto, vídeo pesado deve ser usado no PC.

---

## 5. Android

Para testar no celular:

```cmd
adb devices
```

Se aparecer:

```text
device
```

o celular está conectado.

Build debug:

```cmd
npm.cmd run android:build
```

Procurar APK:

```cmd
dir /s /b src-tauri\gen\android\app\build\outputs\apk\*.apk
```

Instalar APK manualmente:

```cmd
adb install -r caminho_do_apk.apk
```

Atenção:

```text
- Android pode ter limitações de acesso a arquivos.
- Vídeos ainda precisam de backend mobile específico.
- Imagens e compactação dependem do arquivo ser importado corretamente.
```

---

## 6. Problemas comuns

### Backend indisponível

Causa provável:

```text
window.__TAURI__ não está disponível.
```

Verifique em `src-tauri/tauri.conf.json`:

```json
"withGlobalTauri": true
```

Também verifique se está rodando pelo Tauri:

```cmd
npm.cmd run dev
```

Não abra `src/index.html` diretamente no navegador.

---

### Botão branco / botão nativo aparecendo

Causa provável:

```text
input type="file" apareceu na tela ou CSS foi quebrado.
```

No `index.html`, inputs de arquivo devem ter:

```html
class="native-picker"
```

E o CSS deve esconder:

```css
input[type="file"],
.native-picker {
  position: absolute !important;
  width: 1px !important;
  height: 1px !important;
  opacity: 0 !important;
  pointer-events: none !important;
}
```

---

### Apareceu `$1` na tela ou no código

Causa:

```text
Erro de substituição automática.
```

Solução:

```text
Pesquisar no index.html por $1 e apagar a linha inteira.
```

---

### Abrir local não funciona

Verifique se está usando o `lib.rs` correto em:

```text
src-tauri/src/lib.rs
```

Não coloque em:

```text
src/lib.rs
src-tauri/lib.rs
```

---

### npm run dev não existe

Verifique se o `package.json` atualizado foi colocado na raiz do projeto:

```text
reizip/package.json
```

Depois rode:

```cmd
npm.cmd install
```

---

## 7. Build do Windows

Quando tudo estiver funcionando:

```cmd
npm.cmd run build
```

Saída esperada:

```text
src-tauri\target\release\bundle\
```

Pode aparecer:

```text
.msi
.exe
.nsis
```

dependendo da configuração e ambiente.

---

## 8. Checklist antes de entregar para alguém

Antes de mandar para outra pessoa, testar:

```text
[ ] Abre sem erro
[ ] Tela de abertura aparece
[ ] Tema claro funciona
[ ] Tema escuro funciona
[ ] Compacta ZIP
[ ] Abre local do arquivo
[ ] Extrai ZIP
[ ] Converte imagem
[ ] Feedback abre e-mail
[ ] Pix copia chave
[ ] Não aparece botão branco/nativo
[ ] Não aparece $1
[ ] Build Windows gera instalador
```

---

## 9. Ideias futuras

Prioridade alta:

```text
- histórico de arquivos processados
- progresso real de vídeo
- QR Code Pix estático
- tela "Primeiros passos"
- modo mobile ainda mais simples
- ajuda integrada dentro do app
```

Prioridade média:

```text
- arrastar arquivos do Explorer para dentro do app
- botão para limpar cache temporário
- suporte melhor para Android
- FFmpeg mobile
- logs de erro exportáveis
```

Prioridade futura:

```text
- atualizador automático
- site oficial
- assinatura/certificado de instalador
- loja Microsoft Store
```

---

## 10. Observações importantes

O ReiZip processa arquivos localmente.

A chave Pix é apenas uma tela de apoio simples. Não há confirmação automática de pagamento, porque isso exigiria API oficial ou servidor com webhook.

Vídeos no PC dependem do FFmpeg instalado.

iOS não será prioridade neste projeto.
