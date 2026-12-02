# Assinar a extensão no AMO (não listada) e reativar a verificação de assinatura

Tarefa do Daniel (precisa da conta do AMO). O xpi já está pronto.

## 1. Gerar o xpi
```bash
./scripts/empacotar-extensao.sh   # cria dist/cofresenhas-<versao>.xpi
```
Cada envio ao AMO exige versão nova no `extension/manifest.json` (atual: 1.1.0).

## 2. Enviar ao AMO como "não listada"
1. Entre em https://addons.mozilla.org/developers/ com a sua conta.
2. "Submit a New Add-on" (ou, se o id `cofresenhas@hoffserv.lan` já existe, "Upload New Version").
3. Escolha **"On your own" (não listada)**, não "On this site".
4. Envie `dist/cofresenhas-1.1.0.xpi` e aguarde a validação automática.
5. Se pedir código-fonte ou notas, informe: sem build, o código é JS puro da pasta `extension/`.
6. Baixe o `.xpi` assinado na página da versão.

## 3. Instalar no LibreWolf
1. Instale o xpi assinado (arraste para o LibreWolf ou use about:addons > engrenagem > Instalar a partir de arquivo).
2. Em `about:config`, volte `xpinstall.signatures.required` para `true`.
3. Reinicie e confira em about:addons que a extensão não mostra aviso de "não verificada".

## 4. Proxy Squid (:3128)
A extensão responde ao desafio de autenticação do proxy com uma credencial **guardada no próprio cofre**:
crie um item cuja URL seja o host do proxy (ex.: `proxy.hoffserv.lan`), com o usuário e a senha do Squid. É preciso estar logado na extensão; sem login, o navegador pergunta como antes.
